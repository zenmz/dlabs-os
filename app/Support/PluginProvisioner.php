<?php

namespace App\Support;

use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Provisioning prasyarat OS milik plugin (mis. DWebEnv: brew nginx/supervisor/mariadb/postgresql,
 * konfigurasi php-fpm, sudoers). Sengaja DILEPAS dari core installer: `bin/install.sh` cukup
 * menyiapkan kernel (php/composer/node/redis/laravel/launchd), sisanya milik plugin.
 *
 * Kontrak = konvensi skrip (bukan menjejalkan bash kompleks ke JSON manifest): plugin
 * mendeklarasikan di plugins/{Nama}/manifest.json:
 *   "provision": { "script": "provision.sh", "teardown": "teardown.sh" }
 * script relatif ke folder backend plugin. Skrip WAJIB idempoten (aman diulang) — sama seperti
 * STEP 2–8 install.sh lama yang sudah cek `brew list`/`cmp` sebelum bertindak.
 *
 * BEDA dari daemon (DaemonManager) & rebuild (PluginLifecycle): provisioning MAHAL + butuh sudo,
 * jadi TIDAK ikut siklus rebuild tiap install/uninstall. Ia hanya dijalankan saat:
 *  - install.sh selesai (sekali): `php artisan provision:sync`
 *  - plugin dgn blok provision baru dipasang: `provision:sync --slug={slug}` (dipanggil plugin:install)
 *  - uninstall: teardown() lewat plugin:uninstall
 */
class PluginProvisioner
{
    /**
     * Plugin terpasang yang mendeklarasikan blok "provision".
     *
     * @return array<string, array{config: array, backendDir: string}> slug => info
     */
    public function discover(): array
    {
        $plugins = [];

        foreach (glob(base_path('plugins/*/manifest.json')) ?: [] as $manifestPath) {
            $manifest = json_decode((string) file_get_contents($manifestPath), true);

            if (! is_array($manifest) || empty($manifest['provision'])) {
                continue;
            }

            $slug = $manifest['slug'] ?? basename(dirname($manifestPath));
            $plugins[$slug] = [
                'config' => $manifest['provision'],
                'backendDir' => dirname($manifestPath),
            ];
        }

        return $plugins;
    }

    /**
     * Jalankan provisioning untuk semua plugin (atau satu slug). Idempoten — skrip plugin
     * yang bertanggung jawab tak mengulang kerja.
     *
     * @return array<string, string> ringkasan per slug
     */
    public function sync(?string $only = null, bool $teardown = false): array
    {
        $summary = [];

        foreach ($this->discover() as $slug => $info) {
            if ($only !== null && $slug !== $only) {
                continue;
            }

            if ($teardown) {
                $summary[$slug] = $this->teardown($slug, $info) ? 'teardown dijalankan' : 'tak ada teardown';
            } else {
                $this->provision($slug, $info);
                $summary[$slug] = 'provisioned';
            }
        }

        return $summary;
    }

    /** Jalankan script provision plugin (bash), cwd = root repo, APP_DIR di-set. */
    public function provision(string $slug, ?array $info = null): void
    {
        $info ??= $this->discover()[$slug] ?? throw new RuntimeException("Plugin \"{$slug}\" tak punya blok provision.");
        $script = $info['config']['script'] ?? null;

        if (! $script) {
            throw new RuntimeException("Plugin \"{$slug}\": blok provision tanpa field \"script\".");
        }

        $this->runScript($slug, $info['backendDir'], $script);
    }

    /** Jalankan teardown plugin (kalau dideklarasikan). Return false kalau tak ada. */
    public function teardown(string $slug, ?array $info = null): bool
    {
        $info ??= $this->discover()[$slug] ?? null;

        if (! $info) {
            return false;
        }

        $script = $info['config']['teardown'] ?? null;

        if (! $script) {
            return false;
        }

        $this->runScript($slug, $info['backendDir'], $script);

        return true;
    }

    private function runScript(string $slug, string $backendDir, string $script): void
    {
        $path = $backendDir.'/'.$script;

        if (! is_file($path)) {
            throw new RuntimeException("Script provision plugin \"{$slug}\" tak ditemukan: {$path}");
        }

        if (PHP_OS_FAMILY === 'Windows' && ! BinaryFinder::ada('bash')) {
            throw new RuntimeException("Provision plugin \"{$slug}\" membutuhkan bash yang belum tersedia di PATH Windows. Pasang Git Bash atau sediakan bash di PATH.");
        }

        $result = Process::path(base_path())
            ->env([
                'PATH' => $this->buildPath(),
                'APP_DIR' => base_path(),
                'NONINTERACTIVE' => '1',
            ])
            ->timeout(1800) // provisioning bisa lama (brew install, build DB)
            ->tty(false)
            ->run(['bash', $path]);

        if (! $result->successful()) {
            throw new RuntimeException("Provision plugin \"{$slug}\" gagal (`{$script}`):\n".trim($result->errorOutput() ?: $result->output()));
        }
    }

    /** PATH lengkap untuk skrip provision (brew/php/node) — pola sama dgn PluginLifecycle. */
    private function buildPath(): string
    {
        $home = $_SERVER['HOME'] ?? getenv('HOME') ?: '';
        $candidates = $home ? glob($home.'/.nvm/versions/node/*/bin') : [];
        $nodeBin = $candidates ? end($candidates) : null;

        if (PHP_OS_FAMILY === 'Windows') {
            return implode(PATH_SEPARATOR, array_filter([
                $nodeBin,
                getenv('PATH') ?: '',
            ]));
        }

        $osCandidates = PHP_OS_FAMILY === 'Linux'
            ? ['/home/linuxbrew/.linuxbrew/bin']
            : ['/opt/homebrew/bin', '/opt/homebrew/sbin', '/opt/homebrew/opt/php@8.5/bin'];

        return implode(PATH_SEPARATOR, array_filter([
            $nodeBin,
            ...$osCandidates,
            getenv('PATH') ?: '/usr/bin:/bin:/usr/sbin:/sbin',
        ]));
    }
}
