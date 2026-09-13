<?php

namespace App\Console\Commands;

use App\Support\BinaryFinder;
use App\Support\CoreBundle;
use App\Support\Daemon\BuildTarget;
use App\Support\TargetRuntime;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\File;
use Illuminate\Support\Facades\Process;
use RuntimeException;

use function Laravel\Prompts\confirm;

/**
 * Rakit artefak rilis core untuk OS+arch mesin ini.
 *
 * Jalur ini TIDAK memakai `package:prune-noncore`: perintah itu menghapus folder di
 * pohon kerja, dan sejak ADR-044 paket non-bawaan tak tercatat core mana pun. Yang
 * dipakai penanda yang sama (`"protected": true`) sebagai kriteria INKLUSI —
 * lihat App\Support\CoreBundle.
 */
class CoreBundleCommand extends Command
{
    protected $signature = 'core:bundle
        {--versi= : Label versi artefak (bawaan: tag git terdekat, atau short-SHA)}
        {--out= : Direktori tujuan artefak (bawaan: storage/app/bundles)}
        {--staging= : Direktori kerja (bawaan: direktori temporer; isinya dihapus lebih dulu)}
        {--port=5758 : Port HTTP yang ditulis ke unit sidecar & installer}
        {--target=* : Sasaran os-arch (mis. linux-arm64, windows-amd64). Boleh diulang; bawaan: mesin ini}
        {--cache= : Folder cache unduhan runtime lintas-arch (bawaan: temp)}
        {--cache-daemon= : Folder cache kompilasi daemon Rust (bawaan: di dalam --cache)}
        {--tanpa-cache-daemon : Selalu kompilasi daemon dari nol}
        {--tanpa-wheel-python : Jangan bawa wheel daemon Python — pemasangannya akan menuntut jaringan}
        {--tanpa-daemon : Lewati kompilasi daemon — artefak jadi TIDAK bisa dipasang, hanya untuk memeriksa isi pohon}
        {--tanpa-arsip : Berhenti di staging, jangan bungkus jadi arsip}
        {--simpan-staging : Jangan hapus direktori staging sesudah selesai}';

    protected $description = 'Rakit artefak rilis core (dependency + aset + daemon + engine) untuk OS mesin ini';

    public function handle(): int
    {
        try {
            $daftar = $this->option('target') ?: [(string) BuildTarget::host()];
            $sasaran = array_map(BuildTarget::dari(...), $daftar);
        } catch (\InvalidArgumentException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $versi = $this->option('versi') ?: $this->versiDariGit();

        // Beberapa sasaran dirakit berurutan, bukan paralel: semuanya berbagi satu cache
        // unduhan dan satu registry cargo, dan dua rakitan yang berebut keduanya cuma saling
        // memperlambat sambil menambah cara baru untuk gagal.
        foreach ($sasaran as $s) {
            if (($kode = $this->rakit($s, $versi)) !== self::SUCCESS) {
                return $kode;
            }
        }

        return self::SUCCESS;
    }

    private function rakit(BuildTarget $sasaran, string $versi): int
    {
        $nama = CoreBundle::namaArtefak($versi, $sasaran);

        $staging = rtrim($this->option('staging') ?: sys_get_temp_dir().'/dlabsos-bundle', '/');
        $staging .= '/'.$nama;

        if ($this->tersentuhPohonKerja($staging)) {
            $this->error('Direktori staging ada di dalam pohon kerja: '.$staging);
            $this->line('  Perakitan tak boleh menulis di base_path() — pilih --staging di luar '.base_path().'.');

            return self::FAILURE;
        }

        $out = rtrim($this->option('out') ?: storage_path('app/bundles'), '/');
        $port = (int) $this->option('port');

        $this->newLine();
        $this->info("Merakit {$nama}".($sasaran->sama(BuildTarget::host()) ? '' : ' — lintas-arch dari '.BuildTarget::host()));

        if (is_dir($staging)) {
            if (! $this->option('no-interaction') && ! confirm("Staging {$staging} sudah ada — hapus?", default: true)) {
                return self::FAILURE;
            }
            File::deleteDirectory($staging);
        }
        File::ensureDirectoryExists($staging);

        $bundle = new CoreBundle($staging, fn (string $pesan) => $this->line($pesan), $sasaran);

        try {
            $this->line('<info>1/7</info> salin pohon core');
            $berkas = $bundle->salinPohon();
            $this->line("  {$berkas} berkas");

            $this->line('<info>2/7</info> dependency PHP');
            $bundle->pasangDependency($this->penafsirPhp(), $this->composer());

            $this->line('<info>3/7</info> aset frontend');
            $bundle->bangunAset($this->npmCli(), $this->nodeBin());

            $this->line('<info>4/7</info> daemon');
            if ($this->option('tanpa-daemon')) {
                $this->warn('  dilewati (--tanpa-daemon) — artefak ini TIDAK bisa dipasang');
            } else {
                $bundle->bangunDaemon($this->penafsirPhp(), $this->cacheDaemon($bundle));
                $bundle->bangunRunner();
                $bundle->pangkasSisaBuild();
            }

            $this->line('<info>5/7</info> engine + runtime');
            $bundle->tanamWheelPython($this->option('tanpa-wheel-python') ? null : $this->pip());
            $bundle->tanamRuntime(
                (new TargetRuntime($sasaran, $this->cacheUnduhan(), fn (string $p) => $this->line($p)))
                    ->siapkan($this->sumberRuntime()),
            );

            $this->line('<info>6/7</info> unit, installer, manifest');
            $bundle->tulisDropinSidecar($port);
            $bundle->salinDropinRepo($this->penafsirPhp());
            $bundle->tulisInstaller($port);
            // Sebelum manifest: sha256-nya sendiri ikut tercatat di sana.
            $bundle->tulisPemeriksaKeutuhan();
            $manifest = $bundle->tulisManifest($versi);
            $bundle->tulisReadme($manifest, $port);

            $this->line('<info>7/7</info> arsip');
            if ($this->option('tanpa-arsip')) {
                $this->info('Staging siap (tanpa arsip): '.$staging);

                return self::SUCCESS;
            }

            $artefak = $bundle->arsipkan($out, $nama);
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());
            $this->line('  Staging dibiarkan untuk diperiksa: '.$staging);

            return self::FAILURE;
        }

        if (! $this->option('simpan-staging')) {
            File::deleteDirectory($staging);
        }

        $this->newLine();
        $this->info('Artefak: '.$artefak.' ('.$this->ukuran($artefak).')');

        foreach ($bundle->catatan() as $catatan) {
            $this->warn('  catatan: '.$catatan);
        }

        return self::SUCCESS;
    }

    /**
     * Staging di dalam base_path() akan menyalin dirinya sendiri sambil tumbuh, dan —
     * lebih buruk — menaruh artefak build di pohon yang dilindungi batas nomor 1 kelas
     * CoreBundle. Diperiksa dengan path yang sudah dinormalkan, bukan dengan str_starts_with
     * pada string mentah, supaya `--staging=/tmp/../Users/dlabs/projects/server.test/x`
     * tak lolos.
     */
    private function tersentuhPohonKerja(string $staging): bool
    {
        $akar = realpath(base_path());
        $calon = $staging;

        // Staging belum tentu ada: naik ke induk terdekat yang ada, lalu normalkan itu.
        while ($calon !== '' && $calon !== '/' && ! file_exists($calon)) {
            $calon = dirname($calon);
        }

        $nyata = realpath($calon);

        return $akar !== false && $nyata !== false && ($nyata === $akar || str_starts_with($nyata.'/', $akar.'/'));
    }

    private function versiDariGit(): string
    {
        $tag = Process::path(base_path())->run(['git', 'describe', '--tags', '--abbrev=0']);
        if ($tag->successful() && trim($tag->output()) !== '') {
            return ltrim(trim($tag->output()), 'v');
        }

        $sha = Process::path(base_path())->run(['git', 'rev-parse', '--short', 'HEAD']);

        return $sha->successful() ? trim($sha->output()) : 'dev';
    }

    /**
     * Sumber engine & toolchain runtime, diambil dari mesin ini. Yang tak ketemu
     * dilaporkan CoreBundle sebagai catatan di README artefak — bukan digagalkan,
     * supaya artefak parsial tetap bisa dirakit dan batasnya terbaca.
     */
    private function sumberRuntime(): array
    {
        $node = $this->nodeBin();
        $npmLib = $node ? dirname(dirname($node)).'/lib/node_modules/npm' : null;

        return [
            'frankenphp' => $this->frankenphp(),
            'node' => $node,
            'npmLib' => $npmLib && is_dir($npmLib) ? $npmLib : null,
            'composer' => $this->composer(),
        ];
    }

    /**
     * Awalan argv penafsir PHP untuk subproses perakitan.
     *
     * TIDAK memakai `PHP_BINARY` begitu saja: konstanta itu KOSONG saat PHP berjalan di
     * bawah `frankenphp php-cli`, dan itulah satu-satunya penafsir di image bundler —
     * tak ada PHP distro di sana. `PHP_BINARY` kosong menghasilkan argv yang diawali
     * string kosong, yang gagal dengan pesan yang tak menyebut PHP sama sekali.
     *
     * @return list<string>
     */
    private function penafsirPhp(): array
    {
        if (PHP_BINARY !== '' && is_executable(PHP_BINARY)) {
            return [PHP_BINARY];
        }

        if ($php = $this->cari('php')) {
            return [$php];
        }

        if ($fp = ($this->cari('frankenphp') ?: (is_file(base_path('frankenphp')) ? base_path('frankenphp') : null))) {
            return [$fp, 'php-cli'];
        }

        throw new RuntimeException('Tak ada penafsir PHP yang bisa dipakai untuk merakit (PHP_BINARY kosong, `php` dan `frankenphp` tak ada di PATH).');
    }

    /**
     * Engine FrankenPHP yang akan DIBAWA artefak — dipilih dengan MENJALANKANNYA, bukan
     * dengan memeriksa keberadaan berkasnya.
     *
     * Dua kelas cacat yang hanya tertangkap dengan menjalankan:
     *
     * 1. **Platform salah.** Saat perakitan berjalan di container dengan pohon kerja
     *    di-mount, `base_path('frankenphp')` adalah binary macOS milik mesin host — ia ada,
     *    bisa dibaca, dan akan mendarat di artefak Linux tanpa satu pun keluhan sampai
     *    seseorang menjalankannya.
     * 2. **Unduhan terpotong.** Berkas yang tak utuh tetap bisa di-chmod dan terlihat wajar,
     *    lalu SIGSEGV saat dijalankan — jauh dari sini, di mesin pemakai.
     *
     * PATH didahulukan karena di sanalah engine milik LINGKUNGAN PERAKIT berada (image
     * bundler menaruhnya di /usr/local/bin); akar repo jadi cadangan untuk mesin pengembang,
     * tempat `octane:install` menaruhnya dan PATH tak memuatnya.
     */
    private function frankenphp(): ?string
    {
        foreach ([$this->cari('frankenphp'), base_path('frankenphp')] as $calon) {
            if ($calon && is_file($calon) && Process::run([$calon, 'version'])->successful()) {
                return $calon;
            }
        }

        return null;
    }

    /**
     * Cache unduhan runtime. Di LUAR pohon kerja secara bawaan — sama seperti staging, dan
     * untuk alasan yang sama. Di CI ia di-mount sebagai volume supaya rilis berikutnya tak
     * menarik ulang ratusan MB.
     */
    private function cacheUnduhan(): string
    {
        return rtrim($this->option('cache') ?: sys_get_temp_dir().'/dlabsos-bundle-cache', '/');
    }

    /**
     * Folder `target/` persisten untuk rakitan ini, atau null kalau tak dipakai.
     *
     * Jalur image sudah punya padanannya (cache mount BuildKit di stage `deps`); jalur bundle
     * selama ini mengompilasi iroh dari nol tiap kali karena stagingnya selalu baru. Cache
     * registry cargo yang di-mount CI hanya menutup UNDUHAN dependency, bukan kompilasinya.
     *
     * Null saat rustc tak ada: tanpa versinya kunci cache tak bisa dibentuk, dan cache tanpa
     * kunci versi adalah cara menyimpan hasil dari toolchain yang salah.
     */
    private function cacheDaemon(CoreBundle $bundle): ?string
    {
        if ($this->option('tanpa-cache-daemon')) {
            return null;
        }

        $rustc = Process::run(['rustc', '-V']);

        if (! $rustc->successful()) {
            return null;
        }

        $akar = rtrim($this->option('cache-daemon') ?: $this->cacheUnduhan().'/target', '/');

        return $akar.'/'.$bundle->kunciCacheDaemon(trim($rustc->output()));
    }

    /**
     * pip mesin perakit, dipanggil sebagai `python -m pip`.
     *
     * Modul, bukan executable `pip`: di sebagian distro `pip` telanjang tak ada sementara
     * modulnya ada, dan versi penafsir perakit tak perlu cocok dengan yang wheel-nya diunduh
     * (`pip download --python-version`).
     *
     * @return list<string>|null
     */
    private function pip(): ?array
    {
        foreach (['python3', 'python'] as $bin) {
            if (($path = $this->cari($bin)) && Process::run([$path, '-m', 'pip', '--version'])->successful()) {
                return [$path, '-m', 'pip'];
            }
        }

        return null;
    }

    private function composer(): ?string
    {
        return $this->cari('composer');
    }

    private function nodeBin(): ?string
    {
        return $this->cari('node');
    }

    /** npm-cli.js, bukan pembungkus shell-nya: ia dijalankan sebagai argumen `node`. */
    private function npmCli(): string
    {
        $node = $this->nodeBin();
        $cli = $node ? dirname(dirname($node)).'/lib/node_modules/npm/bin/npm-cli.js' : null;

        if ($cli === null || ! is_file($cli)) {
            throw new RuntimeException('npm-cli.js tak ditemukan di samping node — perakitan butuh npm untuk membangun aset.');
        }

        return $cli;
    }

    /**
     * TIDAK memakai `command -v`: perintah itu hanya ada di shell POSIX, sementara
     * `Process::run()` di Windows berjalan lewat `cmd.exe` dan selalu gagal di sana —
     * gagalnya terbaca sebagai "perkakasnya tak ada", bukan "caranya salah".
     */
    private function cari(string $bin): ?string
    {
        return BinaryFinder::diPath($bin);
    }

    private function ukuran(string $path): string
    {
        // filesize() membaca cache stat PHP; tanpa dibersihkan ia bisa melaporkan ukuran
        // berkas yang sama dari SEBELUM arsip ditulis, dan angkanya terbaca seperti
        // artefak yang jauh lebih kecil dari yang sebenarnya.
        clearstatcache(true, $path);
        $byte = (int) @filesize($path);

        foreach (['B', 'KB', 'MB', 'GB'] as $satuan) {
            if ($byte < 1024) {
                return round($byte, 1).' '.$satuan;
            }
            $byte /= 1024;
        }

        return round($byte, 1).' TB';
    }
}
