<?php

namespace App\Support;

use App\Events\PluginChanged;
use Illuminate\Support\Facades\Process;

/**
 * Orkestrasi "terapkan perubahan setelah install/uninstall plugin/widget": rebuild bundle
 * Vite, autoload composer, migrasi, sinkron daemon, reload worker Octane.
 *
 * Ini SERVICE CORE dan GENERIK — tidak tahu-menahu plugin konkret (sejalan dgn invariant
 * "core 0-dependency ke plugin"; core memang sudah memiliki discovery/boot plugin lewat
 * PluginManager/WidgetManager). Dua konsumen berbagi satu code path lewat sini:
 *  - Jalur UI (async, non-blocking): App\Jobs\RebuildAssetsJob → dispatch → rebuild()
 *  - Jalur CLI (sinkron): plugin:install/uninstall & widget:install/uninstall → rebuild()
 *
 * Kenapa tiap langkah perlu: import.meta.glob Vite di-resolve saat build (frontend baru tak
 * muncul tanpa build); provider/route backend baru tak aktif di Octane in-memory tanpa
 * octane:reload; migrasi & dump-autoload untuk backend baru; daemon:sync untuk daemon widget;
 * p2p:listen-reload supaya listener mailbox paket baru ikut aktif tanpa restart manual.
 */
class PluginLifecycle
{
    /**
     * Langkah rebuild, berurutan. `optional` = kegagalannya tidak menggagalkan seluruh proses
     * (mis. octane:reload saat worker belum jalan, daemon:sync saat toolchain daemon tak ada).
     *
     * @return array<int, array{label: string, cmd: string, optional?: bool}>
     */
    public function steps(): array
    {
        return [
            // --no-scripts, lalu discovery dipanggil sendiri sebagai langkah berikutnya.
            // Script post-autoload-dump composer adalah `@php artisan package:discover`, dan
            // composer menurunkan `@php` dari konstanta PHP_BINARY — yang KOSONG saat PHP
            // berjalan di bawah `frankenphp php-cli`, yaitu di tiap instalasi hasil
            // `core:bundle`. Composer lalu menyusun perintah cacat dan gagal dengan
            // "Invalid working directory specified, allow_url_fopen=1 does not exist".
            // Memanggilnya sendiri menghasilkan efek yang sama tanpa melewati resolusi itu.
            ['label' => 'Autoload composer', 'cmd' => 'composer dump-autoload -o --no-scripts'],
            ['label' => 'Discovery paket composer', 'cmd' => 'php artisan package:discover'],
            ['label' => 'Build frontend (npm run build)', 'cmd' => 'npm run build'],
            ['label' => 'Migrasi database', 'cmd' => 'php artisan migrate --force'],
            ['label' => 'Sinkronkan daemon (launchd)', 'cmd' => 'php artisan daemon:sync', 'optional' => true],
            // Listener mailbox paket baru didaftarkan di service provider, sementara
            // `p2p:listen` sudah boot sebelum paket itu ada — frame untuk `app`
            // miliknya akan diuras & di-ACK tanpa penanganan, permanen.
            ['label' => 'Muat ulang p2p:listen', 'cmd' => 'php artisan p2p:listen-reload', 'optional' => true],
            ['label' => 'Reload server (octane)', 'cmd' => 'php artisan octane:reload', 'optional' => true],
        ];
    }

    public function stepCount(): int
    {
        return count($this->steps());
    }

    /**
     * Jalankan seluruh langkah. Lapor progress lewat callback (Job → Cache, CLI → console).
     *
     * @param  (callable(string $state, string $label, int $index, int $total, ?string $log): void)|null  $report
     *                                                                                                             $state = running|done|failed
     * @return array{ok: bool, failedStep?: string, log?: string}
     */
    public function rebuild(?callable $report = null): array
    {
        $path = $this->buildPath();
        $steps = $this->steps();
        $total = count($steps);

        foreach ($steps as $i => $step) {
            $report && $report('running', $step['label'], $i + 1, $total, null);

            $result = Process::path(base_path())
                ->env(['PATH' => $path])
                ->timeout((int) config('dsystem.rebuild_timeout', 600))
                ->run($step['cmd']);

            if (! $result->successful() && empty($step['optional'])) {
                $log = trim($result->errorOutput() ?: $result->output());
                $report && $report('failed', $step['label'], $i + 1, $total, $log);

                return ['ok' => false, 'failedStep' => $step['label'], 'log' => $log];
            }
        }

        $report && $report('done', 'Selesai', $total, $total, null);

        // Beritahu paket yang peduli (mis. widget AiChat → invalidate sesi asisten supaya
        // daftar tool MCP-nya refresh setelah plugin baru terpasang/dicopot). Core tak tahu
        // siapa yang mendengarkan.
        PluginChanged::dispatch();

        return ['ok' => true];
    }

    /**
     * PATH untuk Process: node/nvm (tak ada di PATH launchd) + homebrew + php@8.5 + bawaan.
     * `config('dsystem.node_bin')` dibaca kalau ada (override user, degradasi mulus ke null
     * kalau plugin DSystem/config-nya absen — tidak bikin core bergantung ke plugin).
     */
    public function buildPath(): string
    {
        $nodeBin = config('dsystem.node_bin');

        if (! $nodeBin) {
            $home = $_SERVER['HOME'] ?? getenv('HOME') ?: '';
            $candidates = $home ? glob($home.'/.nvm/versions/node/*/bin') : [];
            $nodeBin = $candidates ? end($candidates) : null; // versi terbaru (glob tersortir)
        }

        // runtime/ PALING DEPAN kalau ada: itu penanda instalasi hasil `core:bundle`, yang
        // membawa shim php/composer/npm sendiri dan sengaja tak menuntut satu pun dari
        // sistem. Tanpa ini tiap langkah di steps() memanggil perintah telanjang yang
        // memang tak ada di mesin seperti itu, dan pemasangan paket gagal di langkah pertama.
        $runtime = base_path('runtime');
        $awalan = is_dir($runtime) ? $runtime : null;

        if (PHP_OS_FAMILY === 'Windows') {
            return implode(PATH_SEPARATOR, array_filter([
                $awalan,
                $nodeBin,
                getenv('PATH') ?: '',
            ]));
        }

        $osCandidates = PHP_OS_FAMILY === 'Linux'
            ? ['/home/linuxbrew/.linuxbrew/bin']
            : ['/opt/homebrew/bin', '/opt/homebrew/opt/php@8.5/bin'];

        return implode(PATH_SEPARATOR, array_filter([
            $awalan,
            $nodeBin,
            ...$osCandidates,
            getenv('PATH') ?: '/usr/bin:/bin:/usr/sbin:/sbin',
        ]));
    }
}
