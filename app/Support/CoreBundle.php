<?php

namespace App\Support;

use App\Support\Daemon\BuildTarget;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Rakit artefak rilis core — pohon yang sudah membawa dependency, aset ter-build,
 * daemon terkompilasi, dan engine-nya sendiri, sehingga pemasangan tinggal
 * mengonfigurasi alih-alih mengompilasi.
 *
 * DUA BATAS YANG MENENTUKAN BENTUK KELAS INI.
 *
 * 1. Tak satu pun langkah boleh menulis di base_path(). Pemangkasan paket non-core
 *    di jalur image memakai `package:prune-noncore`, yang MENGHAPUS folder; sejak
 *    ADR-044 paket non-bawaan tak lagi tercatat core, jadi menjalankannya di mesin
 *    pengembang berarti menghapus pekerjaan yang tak ada di git mana pun. Kelas ini
 *    karena itu bekerja dengan INKLUSI: ia menyalin apa yang termasuk ke staging,
 *    dan pohon kerja hanya pernah dibaca.
 *
 * 2. Artefak selalu untuk OS+arch mesin yang merakitnya. Daemon dikompilasi native
 *    (cross-compile Rust ditolak ADR-040) dan engine yang dibawa adalah binary host.
 *    Tak ada opsi --os/--arch: target adalah fakta mesin, bukan pilihan.
 */
class CoreBundle
{
    /** Berkas akar yang ikut. `.env` TIDAK ada di sini — installer yang membuatnya dari .env.example. */
    private const FILES = [
        'artisan',
        'composer.json',
        'composer.lock',
        'package.json',
        'package-lock.json',
        'vite.config.js',
        'php.ini',
        '.env.example',
        '.npmrc',
    ];

    /** Direktori akar yang ikut. `plugins`/`widgets` disaring ProtectedPackage; `storage` dibuat kosong. */
    private const DIRS = [
        'app',
        'bootstrap',
        'config',
        'database',
        'daemons',
        'lang',
        'public',
        'resources',
        'routes',
    ];

    /**
     * Pola path relatif yang tak pernah ikut, di dalam direktori mana pun di atas.
     *
     * `Tests` ada di sini bukan sebagai kerapian: ADR-038 menaruh pengetesan di
     * lingkungan lokal, dan artefak yang membawa suite mengundang seseorang
     * menjalankannya di mesin pemakai dengan DB produksinya.
     */
    private const EXCLUDE = [
        '.git', '.DS_Store', '.gitignore', '.gitattributes',
        'Tests', 'tests', '__pycache__', 'node_modules', '.venv', 'target',
        'bootstrap/cache',
        'public/build',
        'public/hot',
        'daemons/p2p/fixture',
        'daemons/p2p/presence-worker',
        'daemons/drunner/fixture',
        // Dropin milik REPO ini, dan isinya tak dijamin punya pasangan di artefak: satu
        // unit di sana memanggil `php artisan dmigrasi:vpn-jaga`, sementara DMigrasi bukan
        // paket bawaan dan karena itu tak ikut. Yang lolos bukan unit yang mati diam —
        // ia oneshot bercron, jadi ia gagal tiap menit, selamanya. Dropin milik ARTEFAK
        // ditulis tulisDropinSidecar() ke storage/daemons/drunner/units.d/, di luar
        // jangkauan daftar ini.
        'daemons/drunner/units.d',
    ];

    private const EXCLUDE_SUFFIX = ['.sqlite', '.sqlite-journal', '.log'];

    /** Kunci `.env.example` yang nilainya kredensial nyata — dikosongkan sebelum ikut artefak. */
    private const ENV_RAHASIA = ['UNSPLASH_ACCESS_KEY'];

    /** Port admin Octane. Angka yang sama dengan jalur container (.deploy/docker/supervisord.conf). */
    private const PORT_ADMIN_OCTANE = 2019;

    /** @var list<string> */
    private array $catatan = [];

    private readonly BuildTarget $sasaran;

    public function __construct(
        private readonly string $staging,
        private readonly \Closure $report,
        ?BuildTarget $sasaran = null,
    ) {
        $this->sasaran = $sasaran ?? BuildTarget::host();
    }

    public function sasaran(): BuildTarget
    {
        return $this->sasaran;
    }

    /** OS + arch mesin ini, dalam ejaan yang dipakai nama artefak. */
    public static function host(): array
    {
        $arch = match (php_uname('m')) {
            'arm64', 'aarch64' => 'arm64',
            'x86_64', 'AMD64' => 'amd64',
            default => php_uname('m'),
        };

        return [
            'os' => match (PHP_OS_FAMILY) {
                'Darwin' => 'darwin',
                'Linux' => 'linux',
                'Windows' => 'windows',
                default => strtolower(PHP_OS_FAMILY),
            },
            'arch' => $arch,
        ];
    }

    public static function namaArtefak(string $versi, ?BuildTarget $sasaran = null): string
    {
        $sasaran ??= BuildTarget::host();

        return "dlabsos-core-{$versi}-{$sasaran}";
    }

    /** @return list<string> catatan batas yang ditemui saat merakit (masuk ke README artefak) */
    public function catatan(): array
    {
        return $this->catatan;
    }

    // --- langkah ----------------------------------------------------------

    public function salinPohon(): int
    {
        $n = 0;

        foreach (self::FILES as $file) {
            if (is_file(base_path($file))) {
                $this->salinBerkas(base_path($file), $this->staging.'/'.$file);
                $n++;
            }
        }

        foreach (self::DIRS as $dir) {
            $n += $this->salinDirektori(base_path($dir), $this->staging.'/'.$dir, $dir);
        }

        foreach (['plugins', 'widgets'] as $jenis) {
            foreach (glob(base_path($jenis).'/*') ?: [] as $dir) {
                // Kriterianya SAMA dengan yang dipakai image (ADR-019) dan dengan yang
                // melarang paket dicopot — satu penanda, bukan daftar nama di sini.
                if (! is_dir($dir) || ! ProtectedPackage::fromManifestPath($dir.'/manifest.json')) {
                    continue;
                }

                $nama = basename($dir);
                $n += $this->salinDirektori($dir, $this->staging."/{$jenis}/{$nama}", "{$jenis}/{$nama}");
            }
        }

        $this->kerangkaStorage();
        $this->sanitasiContohEnv();

        return $n;
    }

    /**
     * Kosongkan kredensial nyata dari `.env.example` yang ikut artefak.
     *
     * `.env.example` di repo memuat access key Unsplash yang BENAR-BENAR berlaku. Di repo
     * itu satu hal; di artefak rilis ia jadi kredensial yang ikut ke tiap mesin yang
     * memasang DLabsOS, dan tak ada yang akan mencabutnya. Fitur yang memakainya (cari foto
     * background desktop) mati sampai pemakai mengisi key sendiri — itu degradasi yang
     * benar untuk kredensial pihak ketiga.
     */
    private function sanitasiContohEnv(): void
    {
        $path = $this->staging.'/.env.example';

        if (! is_file($path)) {
            return;
        }

        $isi = (string) file_get_contents($path);
        $dikosongkan = [];

        foreach (self::ENV_RAHASIA as $kunci) {
            $pola = '/^('.preg_quote($kunci, '/').'=)(.+)$/m';

            if (preg_match($pola, $isi)) {
                $isi = (string) preg_replace($pola, '$1', $isi);
                $dikosongkan[] = $kunci;
            }
        }

        if ($dikosongkan) {
            file_put_contents($path, $isi);
            $this->catat('Kredensial dikosongkan dari .env.example artefak ('.implode(', ', $dikosongkan)
                .'); isi sendiri di .env kalau fiturnya dibutuhkan.');
        }
    }

    /**
     * storage/ tak pernah disalin: ia memuat log, DB, dan data kasus yang bukan milik
     * artefak. Yang dibuat cuma kerangka kosong yang dituntut framework.
     */
    private function kerangkaStorage(): void
    {
        foreach ([
            'storage/app/private',
            'storage/app/public',
            'storage/framework/cache/data',
            'storage/framework/sessions',
            'storage/framework/testing',
            'storage/framework/views',
            'storage/logs',
            'storage/daemons',
            'bootstrap/cache',
            'database',
        ] as $dir) {
            $path = $this->staging.'/'.$dir;
            if (! is_dir($path)) {
                mkdir($path, 0755, true);
            }
            file_put_contents($path.'/.gitignore', "*\n!.gitignore\n");
        }
    }

    // --- penyalinan -------------------------------------------------------

    private function salinDirektori(string $sumber, string $tujuan, string $relAkar, bool $saring = true): int
    {
        if (! is_dir($sumber)) {
            return 0;
        }

        $n = 0;
        $items = new \RecursiveIteratorIterator(
            new \RecursiveDirectoryIterator($sumber, \FilesystemIterator::SKIP_DOTS),
            \RecursiveIteratorIterator::SELF_FIRST,
        );

        foreach ($items as $item) {
            $rel = substr($item->getPathname(), strlen($sumber) + 1);

            if ($saring && $this->dikecualikan($rel, $relAkar.'/'.$rel)) {
                continue;
            }

            // Symlink TIDAK pernah ikut. `public/storage` menunjuk path absolut mesin
            // perakit (`storage:link`), jadi menyalinnya berarti mengikuti tautan ke tempat
            // yang tak ada di mesin lain — di container dengan pohon kerja di-mount, `copy()`
            // gagal terang-terangan di sini; di mesin yang kebetulan punya path yang sama, ia
            // justru berhasil menyalin isi yang salah. Installer yang membuatnya ulang.
            if ($item->isLink()) {
                continue;
            }

            $dest = $tujuan.'/'.$rel;

            if ($item->isDir()) {
                if (! is_dir($dest)) {
                    mkdir($dest, 0755, true);
                }

                continue;
            }

            $this->salinBerkas($item->getPathname(), $dest);
            $n++;
        }

        return $n;
    }

    /**
     * Sebuah path dikecualikan kalau SEGMEN mana pun di dalamnya cocok daftar EXCLUDE,
     * atau kalau path relatif-akarnya cocok persis. Dicocokkan per segmen, bukan dengan
     * str_contains: "target" harus membuang `daemons/p2p/target/`, bukan tiap berkas yang
     * kebetulan memuat kata itu di namanya.
     */
    private function dikecualikan(string $rel, string $relPenuh): bool
    {
        foreach (explode('/', $rel) as $segmen) {
            if (in_array($segmen, self::EXCLUDE, true)) {
                return true;
            }
        }

        foreach (self::EXCLUDE as $pola) {
            if (str_contains($pola, '/') && ($relPenuh === $pola || str_starts_with($relPenuh, $pola.'/'))) {
                return true;
            }
        }

        foreach (self::EXCLUDE_SUFFIX as $suffix) {
            if (str_ends_with($rel, $suffix)) {
                return true;
            }
        }

        return false;
    }

    private function salinBerkas(string $sumber, string $tujuan): void
    {
        $dir = dirname($tujuan);
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }

        if (! copy($sumber, $tujuan)) {
            throw new RuntimeException("Gagal menyalin {$sumber} → {$tujuan}");
        }

        // Bit eksekusi harus ikut: artisan, skrip provision plugin, dan tiap binary
        // daemon kehilangan maknanya tanpa itu, dan gejalanya "permission denied" di
        // mesin pemakai, jauh dari sini.
        chmod($tujuan, fileperms($sumber) & 0777);
    }

    // --- dependency & aset ------------------------------------------------

    /**
     * @param  list<string>  $php  awalan argv penafsir PHP — satu path, atau dua elemen
     *                             untuk engine yang menuntut subperintah (`frankenphp php-cli`)
     */
    public function pasangDependency(array $php, string $composer): void
    {
        // --no-scripts, lalu discovery dipanggil sendiri. Script post-autoload-dump composer
        // adalah `@php artisan package:discover`, dan composer menurunkan `@php` dari
        // konstanta PHP_BINARY — yang KOSONG di bawah `frankenphp php-cli`, yaitu penafsir
        // satu-satunya di image bundler. Composer lalu menyusun perintah cacat dan gagal
        // dengan "Invalid working directory specified, allow_url_fopen=1 does not exist".
        $this->jalankan(
            [...$php, $composer, 'install', '--no-dev', '--no-interaction', '--prefer-dist', '--optimize-autoloader', '--no-scripts'],
            'composer install',
        );

        $this->jalankan([...$php, $this->staging.'/artisan', 'package:discover'], 'package:discover');
    }

    /**
     * Aset dibangun dengan node HOST — ia yang bisa dijalankan di sini. Untuk sasaran lain,
     * `node_modules` SESUDAHNYA ditukar ke binding sasaran.
     *
     * Dua fase, dan urutannya mengikat. Pohon node memuat paket native per-OS/arch
     * (`@rolldown/binding-*`, `@tailwindcss/oxide-*`, `lightningcss-*`): yang dipasang untuk
     * sasaran tak bisa menjalankan build di sini, dan yang dipasang untuk host tak berguna di
     * mesin pemakai saat ia memasang paket kiriman. Jadi bangun dulu dengan host, baru ganti.
     *
     * `node_modules/.cache/laravel-vite-plugin/fonts` diselamatkan melintasi pertukaran: ia
     * lahir dari build fase pertama, dan tanpanya `npm run build` di mesin pemakai menjangkau
     * fonts.bunny.net — yaitu menuntut internet, hal yang artefak ini ada untuk menghapus.
     */
    public function bangunAset(string $npm, string $node): void
    {
        $this->jalankan([$node, $npm, 'ci', '--no-audit', '--no-fund'], 'npm ci');
        $this->jalankan([$node, $npm, 'run', 'build'], 'npm run build');

        if ($this->sasaran->sama(BuildTarget::host())) {
            return;
        }

        $cacheFont = $this->staging.'/node_modules/.cache';
        $simpanan = $this->staging.'/.cache-vite';

        if (is_dir($cacheFont)) {
            rename($cacheFont, $simpanan);
        }

        ($this->report)('  tukar node_modules ke binding '.$this->sasaran);
        $this->hapusDirektori($this->staging.'/node_modules');

        $this->jalankan([
            $node, $npm, 'ci', '--no-audit', '--no-fund',
            '--os='.($this->sasaran->os === 'windows' ? 'win32' : $this->sasaran->os),
            '--cpu='.($this->sasaran->arch === 'amd64' ? 'x64' : $this->sasaran->arch),
        ], 'npm ci ('.$this->sasaran.')');

        if (is_dir($simpanan)) {
            rename($simpanan, $cacheFont);
        }
    }

    /**
     * Bangun tiap daemon yang dideklarasikan manifest DI DALAM staging, lewat artisan
     * staging — bukan lewat DaemonManager proses ini, yang base_path()-nya pohon kerja
     * dan akan menaruh artefaknya di storage/ mesin ini.
     */
    /** @param  list<string>  $php  awalan argv penafsir PHP — lihat pasangDependency() */
    public function bangunDaemon(array $php): void
    {
        // .env sementara supaya artisan staging bisa boot. Ia WAJIB dihapus lagi: artefak
        // yang membawanya memasang instalasi ber-APP_KEY yang sama dengan tiap instalasi
        // lain dari artefak yang sama, dan installer tak akan membuat yang baru karena
        // berkasnya sudah ada.
        $env = $this->staging.'/.env';
        $sementara = ! is_file($env);

        if ($sementara) {
            copy($this->staging.'/.env.example', $env);
        }

        try {
            // Daemon Python dilewati: venv-nya TIDAK ikut artefak (path absolutnya terikat
            // mesin perakit — lihat pangkasSisaBuild()), jadi membangunnya di sini adalah
            // pekerjaan yang hasilnya langsung dibuang. Ia juga tak selalu bisa: image
            // bundler berbasis bullseye membawa Python 3.9, sementara sebagian dependency
            // daemon menuntut yang lebih baru — kegagalan yang tak ada gunanya ditanggung.
            $this->jalankan(
                [...$php, $this->staging.'/artisan', 'daemon:build', '--force', '--lewati-runtime=python', '--target='.$this->sasaran],
                'daemon:build',
            );
        } finally {
            if ($sementara && is_file($env)) {
                unlink($env);
            }
        }
    }

    /**
     * Buang sisa build yang LAHIR DI STAGING sesudah pohon disalin.
     *
     * Daftar kecuali penyalinan tak bisa menangkap apa pun di sini, dan itu bukan
     * kelalaiannya: `target/`, `.venv/`, dan cache bootstrap belum ada saat pohon
     * disalin — ketiganya dibuat oleh langkah build yang berjalan sesudahnya. Tanpa
     * pemangkasan ini artefak membengkak berkali lipat oleh direktori build Rust, dan
     * dua di antaranya tak cuma besar melainkan SALAH di mesin tujuan:
     *
     * - `.venv/` memuat path absolut di `pyvenv.cfg` dan tiap shebang `bin/`. Di mesin
     *   tujuan path itu tak ada, dan gejalanya bukan galat pemasangan melainkan daemon
     *   yang tak pernah menyala.
     * - `bootstrap/cache/*.php` adalah hasil discovery di mesin perakit. Ia diregenerasi
     *   installer lewat `package:discover`; membawanya berarti satu berkas yang bisa
     *   basi diam-diam terhadap paket yang benar-benar ada di artefak.
     *
     * @return list<string> path relatif yang dibuang
     */
    public function pangkasSisaBuild(): array
    {
        $dibuang = [];

        $direktori = array_merge(
            glob($this->staging.'/storage/daemons/*/.venv', GLOB_ONLYDIR) ?: [],
            glob($this->staging.'/daemons/*/target', GLOB_ONLYDIR) ?: [],
            glob($this->staging.'/{plugins,widgets}/*/daemon/*/target', GLOB_ONLYDIR | GLOB_BRACE) ?: [],
            glob($this->staging.'/{plugins,widgets}/*/daemon/*/.venv', GLOB_ONLYDIR | GLOB_BRACE) ?: [],
        );

        foreach ($direktori as $dir) {
            $this->hapusDirektori($dir);
            $dibuang[] = substr($dir, strlen($this->staging) + 1);
        }

        foreach (glob($this->staging.'/bootstrap/cache/*.php') ?: [] as $berkas) {
            unlink($berkas);
            $dibuang[] = substr($berkas, strlen($this->staging) + 1);
        }

        if ($dibuang) {
            ($this->report)('  dipangkas: '.implode(', ', $dibuang));
        }

        $venv = array_filter($dibuang, fn (string $p) => str_ends_with($p, '.venv'));
        if ($venv) {
            $this->catat('venv Python tak ikut artefak: path absolutnya terikat mesin perakit. '
                .'`daemon:sync` membangunnya ulang saat pasang kalau python3 ada.');
        }

        return $dibuang;
    }

    private function hapusDirektori(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }

        $items = new \RecursiveIteratorIterator(
            new \RecursiveDirectoryIterator($dir, \FilesystemIterator::SKIP_DOTS),
            \RecursiveIteratorIterator::CHILD_FIRST,
        );

        foreach ($items as $item) {
            $item->isDir() && ! $item->isLink() ? rmdir($item->getPathname()) : unlink($item->getPathname());
        }

        rmdir($dir);
    }

    /**
     * drunnerd dibangun terpisah: manifest-nya sengaja tanpa blok "daemon" supaya ia tak
     * ditemukan sebagai unit dan berakhir mengawasi dirinya sendiri — jadi `daemon:build`
     * memang tak akan pernah menyentuhnya.
     */
    public function bangunRunner(): void
    {
        $keluaran = $this->staging.'/storage/daemons/drunner/drunnerd'.$this->sasaran->exe();

        if (! is_dir(dirname($keluaran))) {
            mkdir(dirname($keluaran), 0755, true);
        }

        // GOOS/GOARCH lewat env, bukan lewat perintah: sama dengan jalur daemon lain, dan Go
        // memang membacanya sendiri. drunnerd pure-Go (modernc/sqlite, tanpa cgo), jadi
        // lintas-arch di sini tak menuntut linker apa pun.
        $this->jalankan(
            ['go', 'build', '-o', $keluaran, '.'],
            'go build drunnerd',
            $this->staging.'/daemons/drunner',
            $this->sasaran->env(),
        );
    }

    // --- engine & runtime -------------------------------------------------

    /**
     * Bawa engine ke dalam artefak: FrankenPHP (yang sekaligus PHP CLI lewat
     * `frankenphp php-cli`, jadi instalasi tak butuh PHP sistem sama sekali),
     * plus node/npm/composer yang dibutuhkan saat MEMASANG paket kiriman —
     * `PluginLifecycle::steps()` menjalankan `composer dump-autoload` + `npm run build`
     * di mesin tujuan, dan keduanya tak boleh menuntut toolchain yang dipasang sendiri.
     *
     * @param  array{frankenphp: ?string, node: ?string, npmLib: ?string, composer: ?string}  $sumber
     */
    public function tanamRuntime(array $sumber): void
    {
        $runtime = $this->staging.'/runtime';
        if (! is_dir($runtime)) {
            mkdir($runtime, 0755, true);
        }

        // Octane mencari binary FrankenPHP di akar instalasi, bukan di runtime/ —
        // memindahkannya ke sana membuat `octane:start` mengunduh salinannya sendiri
        // saat pertama dinyalakan, persis unduhan yang artefak ini ada untuk menghapus.
        if ($sumber['frankenphp'] && is_file($sumber['frankenphp'])) {
            $this->salinBerkas($sumber['frankenphp'], $this->staging.'/frankenphp');
            chmod($this->staging.'/frankenphp', 0755);
        } elseif ($this->sasaran->os !== 'windows') {
            $this->catat('Engine FrankenPHP TIDAK ikut — instalasi akan menuntut PHP sistem.');
        }

        // Windows tak dapat FrankenPHP (ADR-049): yang dibawa PHP resmi Windows sebagai
        // FOLDER UTUH — php.exe menuntut DLL runtime dan folder ext/ di sampingnya, jadi
        // menyalin php.exe sendirian menghasilkan berkas yang ada dan tak bisa jalan — plus
        // rr.exe sebagai server Octane.
        if (($sumber['phpDir'] ?? null) && is_dir($sumber['phpDir'])) {
            $this->salinDirektori($sumber['phpDir'], $runtime, 'runtime', saring: false);
        }

        if (($sumber['rr'] ?? null) && is_file($sumber['rr'])) {
            $this->salinBerkas($sumber['rr'], $this->staging.'/rr'.$this->sasaran->exe());
            chmod($this->staging.'/rr'.$this->sasaran->exe(), 0755);
        } elseif ($this->sasaran->os === 'windows') {
            $this->catat('rr (RoadRunner) TIDAK ikut — Octane tak punya server di artefak Windows ini.');
        }

        if ($sumber['node'] && is_file($sumber['node'])) {
            $this->salinBerkas($sumber['node'], $runtime.'/node'.$this->sasaran->exe());
            chmod($runtime.'/node'.$this->sasaran->exe(), 0755);
        } else {
            $this->catat('Binary node TIDAK ikut — pemasangan paket berjendela akan gagal di mesin tanpa node.');
        }

        if ($sumber['npmLib'] && is_dir($sumber['npmLib'])) {
            // TANPA saringan: pohon npm memuat node_modules-nya sendiri, dan itu ada di
            // daftar kecuali. Menyaringnya menghasilkan npm yang terpasang tapi tak bisa
            // menjalankan satu perintah pun.
            $this->salinDirektori($sumber['npmLib'], $runtime.'/npm-cli', 'runtime/npm-cli', saring: false);
        } else {
            $this->catat('npm TIDAK ikut — lihat catatan node di atas.');
        }

        if ($sumber['composer'] && is_file($sumber['composer'])) {
            $this->salinBerkas($sumber['composer'], $runtime.'/composer.phar');
        } else {
            $this->catat('composer TIDAK ikut — `composer dump-autoload` saat memasang paket akan menuntut composer sistem.');
        }

        $this->tulisShim($runtime);
    }

    /**
     * Shim `php`, `composer`, dan `npm` di runtime/ — bukan kerapian, melainkan syarat
     * agar paket kiriman bisa dipasang sama sekali.
     *
     * `PluginLifecycle::steps()` menjalankan `composer dump-autoload -o`, `npm run build`,
     * dan `php artisan …` sebagai perintah TELANJANG yang dicari di PATH. Instalasi hasil
     * bundle tak punya satu pun dari sistem — itu justru intinya — jadi tanpa shim ini
     * tiap pemasangan paket gagal di langkah pertama.
     *
     * Shim ini TIDAK menyelamatkan `@php` milik composer: di bawah `frankenphp php-cli`
     * konstanta `PHP_BINARY` kosong, dan composer memakai konstanta itu — bukan PATH —
     * untuk menjalankan script post-autoload-dump. Yang menanganinya `PluginLifecycle`,
     * dengan `--no-scripts` plus `package:discover` sebagai langkah tersendiri.
     */
    private function tulisShim(string $runtime): void
    {
        if ($this->sasaran->os === 'windows') {
            $this->tulisShimWindows($runtime);

            return;
        }

        // $0 dipakai untuk menemukan akar instalasi: artefak dibongkar ke mana saja, jadi
        // tak ada satu pun path absolut yang boleh ditanam di sini.
        $prolog = '#!/usr/bin/env sh'."\n".'AKAR="$(cd "$(dirname "$0")/.." && pwd)"'."\n";

        $shim = [
            'php' => 'exec "$AKAR/frankenphp" php-cli "$@"',
            'composer' => 'exec "$AKAR/frankenphp" php-cli "$AKAR/runtime/composer.phar" "$@"',
            'npm' => 'exec "$AKAR/runtime/node" "$AKAR/runtime/npm-cli/bin/npm-cli.js" "$@"',
            'npx' => 'exec "$AKAR/runtime/node" "$AKAR/runtime/npm-cli/bin/npx-cli.js" "$@"',
        ];

        foreach ($shim as $nama => $baris) {
            $path = $runtime.'/'.$nama;
            file_put_contents($path, $prolog.$baris."\n");
            chmod($path, 0755);
        }
    }

    /**
     * Padanan Windows: `.cmd`, bukan skrip `sh`.
     *
     * Windows tak punya `sh`, dan shebang tak berarti apa-apa di sana — shim POSIX yang
     * terbawa ke artefak Windows adalah berkas yang ADA tapi tak pernah bisa dijalankan,
     * dan `PluginLifecycle` akan melaporkan "composer tak ditemukan" di mesin yang
     * artefaknya justru membawanya.
     *
     * `%~dp0` = folder skrip ini, jadi akarnya tetap diturunkan dari letak berkas — sama
     * seperti `$0` di sisi POSIX, bukan path yang ditanam saat merakit.
     *
     * PHP-nya `runtime\php.exe`: FrankenPHP tak punya build Windows, jadi `frankenphp
     * php-cli` tak tersedia di sana (lihat ADR-049 dan install.ps1).
     */
    private function tulisShimWindows(string $runtime): void
    {
        $shim = [
            'php' => '"%~dp0php.exe" %*',
            'composer' => '"%~dp0php.exe" "%~dp0composer.phar" %*',
            'npm' => '"%~dp0node.exe" "%~dp0npm-cli\\bin\\npm-cli.js" %*',
            'npx' => '"%~dp0node.exe" "%~dp0npm-cli\\bin\\npx-cli.js" %*',
        ];

        foreach ($shim as $nama => $baris) {
            file_put_contents(
                $runtime.'/'.$nama.'.cmd',
                "@echo off\r\n".$baris."\r\n",
            );
        }
    }

    // --- manifest ---------------------------------------------------------

    /**
     * @param  array<string, string>  $tambahan
     */
    public function tulisManifest(string $versi, array $tambahan = []): array
    {
        $manifest = array_merge([
            'nama' => 'dlabsos-core',
            'versi' => $versi,
            'os' => $this->sasaran->os,
            'arch' => $this->sasaran->arch,
            'commit' => $this->commit(),
            // Versi PHP yang DIBAWA artefak, bukan yang merakitnya: keduanya berbeda begitu
            // artefak dirakit lintas-arch, dan yang berarti bagi pemakai cuma yang pertama.
            'php' => $this->sasaran->os === 'windows' ? TargetRuntime::PHP_WINDOWS : TargetRuntime::FRANKENPHP.' (FrankenPHP)',
            'dirakit_di' => (string) BuildTarget::host(),
            'daemon' => $this->daemonTerbawa(),
            'sha256' => $this->sidikArtefakBesar(),
            'catatan' => $this->catatan,
        ], $tambahan);

        file_put_contents(
            $this->staging.'/MANIFEST.json',
            json_encode($manifest, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n",
        );

        return $manifest;
    }

    /** Binary daemon yang benar-benar ada di artefak — dibaca dari disk, bukan dari daftar harapan. */
    private function daemonTerbawa(): array
    {
        $hasil = [];

        foreach (glob($this->staging.'/storage/daemons/*', GLOB_ONLYDIR) ?: [] as $dir) {
            $berkas = array_values(array_filter(
                glob($dir.'/*') ?: [],
                fn ($f) => is_file($f) && is_executable($f),
            ));

            if ($berkas) {
                $hasil[basename($dir)] = array_map('basename', $berkas);
            }
        }

        return $hasil;
    }

    /**
     * sha256 untuk berkas yang menentukan bahwa artefak ini utuh — engine dan tiap binary
     * daemon. Bukan seluruh pohon: puluhan ribu hash membuat MANIFEST tak terbaca manusia,
     * dan integritas arsipnya sendiri dijamin di lapisan lain.
     */
    private function sidikArtefakBesar(): array
    {
        $sidik = [];

        foreach (array_merge(
            glob($this->staging.'/frankenphp') ?: [],
            glob($this->staging.'/runtime/*') ?: [],
            glob($this->staging.'/storage/daemons/*/*') ?: [],
        ) as $berkas) {
            if (! is_file($berkas)) {
                continue;
            }

            $rel = substr($berkas, strlen($this->staging) + 1);
            $sidik[$rel] = hash_file('sha256', $berkas);
        }

        return $sidik;
    }

    private function commit(): string
    {
        $hasil = Process::path(base_path())->run(['git', 'rev-parse', '--short', 'HEAD']);

        return $hasil->successful() ? trim($hasil->output()) : 'tak-diketahui';
    }

    // --- arsip ------------------------------------------------------------

    /**
     * @return string path artefak
     */
    public function arsipkan(string $out, string $nama): string
    {
        if (! is_dir($out)) {
            mkdir($out, 0755, true);
        }

        // Bentuk arsip mengikuti SASARAN, bukan mesin perakit: zip Windows dirakit dari Linux.
        if ($this->sasaran->os === 'windows') {
            return $this->arsipkanZip($out, $nama);
        }

        // gzip, BUKAN zstd — dan ini diukur, bukan disukai. Di Debian 11, Ubuntu 20.04,
        // Ubuntu 24.04, Rocky 9, dan Alpine yang baru dipasang, `tar` dan `gzip` ADA di
        // kelimanya sementara `zstd` dan `xz` TIDAK ADA di satu pun. Artefak ber-zstd
        // menuntut pemakainya memasang alat dulu — yaitu menuntut internet, persis hal yang
        // artefak ini ada untuk menghapus. Selisih ukurannya harga yang dibayar sadar.
        $ext = 'tar.gz';
        $artefak = rtrim($out, '/')."/{$nama}.{$ext}";

        // Direktori staging SUDAH bernama sama dengan artefak (dijamin pemanggil), jadi
        // `tar -C induk <nama>` melahirkan satu folder pembungkus tanpa perlu menulis
        // ulang path di dalam arsip — bentuk yang sama di bsdtar maupun GNU tar.
        if (basename($this->staging) !== $nama) {
            throw new RuntimeException('Nama staging harus sama dengan nama artefak: '.basename($this->staging)." != {$nama}");
        }

        $hasil = Process::timeout(3600)->run(['sh', '-c', sprintf(
            'tar -czf %s -C %s %s',
            escapeshellarg($artefak),
            escapeshellarg(dirname($this->staging)),
            escapeshellarg($nama),
        )]);

        if (! $hasil->successful()) {
            throw new RuntimeException('Pengarsipan gagal: '.trim($hasil->errorOutput() ?: $hasil->output()));
        }

        return $artefak;
    }

    private function arsipkanZip(string $out, string $nama): string
    {
        $artefak = rtrim($out, '/')."/{$nama}.zip";

        $zip = new \ZipArchive;
        if ($zip->open($artefak, \ZipArchive::CREATE | \ZipArchive::OVERWRITE) !== true) {
            throw new RuntimeException("Gagal membuat {$artefak}");
        }

        $items = new \RecursiveIteratorIterator(
            new \RecursiveDirectoryIterator($this->staging, \FilesystemIterator::SKIP_DOTS),
            \RecursiveIteratorIterator::SELF_FIRST,
        );

        foreach ($items as $item) {
            $rel = $nama.'/'.substr($item->getPathname(), strlen($this->staging) + 1);
            $item->isDir() ? $zip->addEmptyDir($rel) : $zip->addFile($item->getPathname(), $rel);
        }

        $zip->close();

        return $artefak;
    }

    // --- unit, installer, README -----------------------------------------

    /**
     * Sidecar Laravel (HTTP, queue, listener P2P, broadcast) dideklarasikan sebagai dropin
     * drunnerd DI DALAM ARTEFAK, bukan di pohon repo.
     *
     * Bedanya bukan selera. Dropin yang di-commit akan ditemukan drunnerd mesin pengembang
     * pada reload berikutnya, dan ia akan menyalakan Octane KEDUA di samping yang sudah
     * dijalankan launchd lewat deploy/service.sh — dua proses berebut port 5758, yang tak
     * berteriak sama sekali. Instalasi hasil bundle tak punya plist apa pun, jadi di sana
     * runner adalah satu-satunya yang menjalankan apa pun, dan itu memang tujuannya:
     * satu layanan tingkat-OS untuk seluruh mesin.
     *
     * Letaknya storage/daemons/drunner/units.d/ (sumber dropin runtime, bukan milik repo).
     */
    public function tulisDropinSidecar(int $port): void
    {
        $dir = $this->staging.'/storage/daemons/drunner/units.d';
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }

        // Windows memanggil php.exe langsung; di tempat lain FrankenPHP merangkap PHP CLI.
        $php = $this->sasaran->os === 'windows'
            ? ['{ROOT}/runtime/php.exe', '{ROOT}/artisan']
            : ['{ROOT}/frankenphp', 'php-cli', '{ROOT}/artisan'];

        $unit = [
            'app-http' => [
                'name' => 'DLabsOS — Octane (HTTP)',
                // --admin-port WAJIB: tanpanya `octane:start --server=frankenphp` keluar dengan
                // "Unable to determine admin port" dan unit-nya crashloop — satu-satunya unit
                // yang menyajikan HTTP, jadi instalasinya tampak selesai lalu tak melayani
                // apa pun. Jalur container sudah menyertakannya (supervisord.conf); dropin ini
                // sempat tidak, dan itu hanya terlihat saat benar-benar dijalankan.
                'program' => $this->sasaran->os === 'windows'
                    ? [...$php, 'octane:start', '--server=roadrunner', '--host=127.0.0.1', '--port='.$port]
                    : [
                        ...$php, 'octane:start', '--server=frankenphp',
                        '--host=127.0.0.1', '--port='.$port, '--admin-port='.self::PORT_ADMIN_OCTANE,
                    ],
                'port' => $port,
                'health' => ['url' => "http://127.0.0.1:{$port}/up", 'failures' => 5],
            ],
            'app-queue' => [
                'name' => 'DLabsOS — queue worker',
                'program' => [...$php, 'queue:work', 'database', '--sleep=1', '--tries=1'],
                'requires' => ['app-http'],
            ],
            'app-p2p-listen' => [
                'name' => 'DLabsOS — listener inbox P2P',
                'program' => [...$php, 'p2p:listen'],
                'requires' => ['p2p'],
            ],
            'app-reverb' => [
                'name' => 'DLabsOS — Reverb (WebSocket)',
                'program' => [...$php, 'reverb:start'],
            ],
        ];

        foreach ($unit as $slug => $spec) {
            $nama = $spec['name'];
            unset($spec['name']);

            file_put_contents($dir."/{$slug}.json", json_encode([
                'slug' => $slug,
                'name' => $nama,
                'kind' => 'core',
                'description' => 'Sidecar Laravel yang di-generate core:bundle. Di instalasi hasil bundle, drunnerd satu-satunya yang menjalankan proses — tak ada plist/unit per-proses selain runner itu sendiri.',
                // HOME wajib: Caddy (yang dipakai FrankenPHP) memperingatkan "unable to
                // determine directory for user configuration" tanpanya lalu menulis ke cwd,
                // dan `reverb`/`octane` mewarisi lingkungan yang sama.
                'daemon' => array_merge(['name' => $slug, 'cwd' => '{ROOT}', 'env' => ['HOME' => '{HOME}']], $spec),
            ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n");
        }
    }

    /** Installer yang ikut artefak — hanya mengonfigurasi, tak pernah mengompilasi. */
    public function tulisInstaller(int $port): void
    {
        $sh = <<<SH
        #!/usr/bin/env bash
        # Pemasangan DLabsOS dari artefak rilis. Tak ada langkah build di sini, dan itu
        # bukan kelalaian: dependency, aset, daemon, dan engine sudah ada di dalam artefak
        # ini. Kalau satu langkah di bawah mulai mengunduh sesuatu, artefaknya yang cacat.
        set -euo pipefail

        AKAR="\$(cd "\$(dirname "\${BASH_SOURCE[0]}")" && pwd)"
        cd "\$AKAR"

        PHP="\$AKAR/frankenphp php-cli"
        [ -x "\$AKAR/frankenphp" ] || { echo "frankenphp tak ada di artefak ini." >&2; exit 1; }

        echo "→ .env"
        # env:init membuat .env dan mengisi tiap kunci yang wajib ada di instalasi baru
        # (REVERB_*, AICHAT_MCP_TOKEN, APP_URL). Ia IDEMPOTEN: nilai yang sudah dikonfigurasi
        # tak pernah ditimpa, jadi menjalankan ulang installer tak memutus tab yang sedang
        # tersambung atau menerbitkan kredensial kedua.
        \$PHP artisan env:init --port={$port}
        grep -q '^APP_KEY=base64:' .env || \$PHP artisan key:generate --force --ansi

        echo "→ discovery paket"
        # bootstrap/cache sengaja kosong di artefak: manifest discovery milik mesin yang
        # merakit, dan yang basi di sana tak pernah berteriak — ia cuma membuat provider
        # paket yang salah ikut/absen saat boot.
        \$PHP artisan package:discover

        echo "→ database"
        mkdir -p database storage/framework/{cache/data,sessions,views} storage/logs bootstrap/cache
        [ -f database/database.sqlite ] || touch database/database.sqlite
        \$PHP artisan migrate --force

        echo "→ tautan storage"
        # public/storage tak ikut artefak (symlink berpath absolut mesin perakit) — dibuat
        # di sini, menunjuk storage/app/public instalasi INI.
        \$PHP artisan storage:link --force

        echo "→ kebijakan root lisensi"
        \$PHP artisan license:root-policy:seed

        echo "→ runner"
        # DLABSOS_RUNNER_LABEL & DLABSOS_RUNNER_ADDR. Kosongkan untuk pemasangan biasa; isi
        # HANYA kalau instalasi ini sengaja dijalankan berdampingan dengan instalasi lain di
        # mesin yang sama. Tanpa keduanya instalasi kedua memakai nama descriptor yang sama
        # (mencabut runner milik yang pertama) dan alamat yang sama (runner kedua keluar
        # dengan kode 3 lalu di-restart terus oleh service-manager).
        # if, bukan `[ … ] && …`: di bawah `set -e` bentuk itu menghentikan SELURUH script
        # begitu tesnya gagal — yaitu di setiap pemasangan normal, yang justru tak menyetel
        # variabel ini.
        LABEL_ARG=""
        if [ -n "\${DLABSOS_RUNNER_LABEL:-}" ]; then
            LABEL_ARG="--label=\$DLABSOS_RUNNER_LABEL"
        fi
        if [ -n "\${DLABSOS_RUNNER_ADDR:-}" ]; then
            LABEL_ARG="\$LABEL_ARG --addr=\$DLABSOS_RUNNER_ADDR"
            # Alamat runner dipakai DUA pihak: runner mengikatnya, dan Laravel
            # menghubunginya lewat config services.drunner.url untuk tahu daemon mana yang
            # sudah pindah tuan. Memindahkan yang pertama saja membuat `daemon:sync`
            # instalasi ini bertanya ke runner instalasi LAIN di alamat bawaan.
            # Tanpa `sed -i`: bentuknya berbeda antara BSD (macOS, butuh argumen kosong)
            # dan GNU (Linux, menolaknya), dan installer ini melayani keduanya.
            grep -v '^DRUNNER_URL=' .env > .env.baru || true
            printf 'DRUNNER_URL=http://%s\\n' "\$DLABSOS_RUNNER_ADDR" >> .env.baru
            mv .env.baru .env
        fi

        # SEBELUM daemon:sync, dan urutannya bukan selera. daemon:sync yang berjalan saat
        # runner belum hidup menyimpulkan mesin ini tak punya runner, lalu menulis satu
        # plist/unit per daemon. Sesudah itu drunnerd MENOLAK menjalankan slug-slug itu —
        # selamanya, sampai `drunnerd ambil-alih` dijalankan tangan — karena plist yang
        # masih ada berarti launchd bisa menyalakan salinan kedua di login berikutnya.
        \$PHP artisan runner:install \$LABEL_ARG

        echo "→ menunggu runner siap"
        # Token ditulis drunnerd saat menyala, dan itulah yang dibaca App\Support\Runner
        # untuk memutuskan "mesin ini punya runner". Menjalankan daemon:sync sedetik
        # setelah runner:install mengadu balapan dengan penulisan token itu.
        TOKEN="storage/daemons/drunner/token"
        # if, bukan `[ … ] && break`: di bawah `set -e` bentuk itu menjatuhkan script pada
        # iterasi pertama yang tokennya BELUM ada — yaitu persis kasus lambat yang loop ini
        # ada untuk menunggunya.
        for _ in \$(seq 1 30); do
            if [ -s "\$TOKEN" ]; then break; fi
            sleep 1
        done

        if [ -s "\$TOKEN" ]; then
            echo "→ daemon"
            # Tiap artefak "ready" sudah ada, jadi seluruh langkah compile dilewati. Yang
            # tersisa cuma unit yang TAK dibawa artefak — venv aichatd — dan pendaftaran,
            # yang kini ditangguhkan ke runner karena ia sudah memegang unit-unitnya.
            \$PHP artisan daemon:sync || echo "  (sebagian daemon dilaporkan bermasalah — lihat di atas)"
        else
            echo "  runner belum menulis token sesudah 30 detik — daemon:sync DILEWATI." >&2
            echo "  Menjalankannya sekarang akan menulis plist yang membuat runner menolak unit-unit itu." >&2
            echo "  Periksa: storage/daemons/drunner/drunnerd status" >&2
        fi

        echo
        echo "Selesai. DLabsOS di http://127.0.0.1:{$port}"
        echo "Keadaan proses: storage/daemons/drunner/drunnerd status"
        SH;

        file_put_contents($this->staging.'/install.sh', $sh."\n");
        chmod($this->staging.'/install.sh', 0755);

        // Jalur Windows ditulis bersama yang lain supaya keduanya tak menyimpang, tapi
        // BELUM pernah dijalankan di mesin Windows mana pun — lihat README artefak.
        $ps = <<<PS
        # Pemasangan DLabsOS dari artefak rilis (Windows).
        # BELUM DIUJI DI MESIN WINDOWS — lihat bagian "Windows" di README.md artefak ini.
        \$ErrorActionPreference = "Stop"
        Set-Location \$PSScriptRoot

        \$php = @("\$PSScriptRoot\\runtime\\php.exe")
        if (Test-Path "\$PSScriptRoot\\frankenphp.exe") { \$php = @("\$PSScriptRoot\\frankenphp.exe", "php-cli") }

        Write-Host "-> .env"
        # Lihat catatan env:init di install.sh.
        & \$php artisan env:init --port={$port}
        if (-not (Select-String -Path ".env" -Pattern '^APP_KEY=base64:' -Quiet)) {
            & \$php artisan key:generate --force
        }

        Write-Host "-> discovery paket"
        & \$php artisan package:discover

        Write-Host "-> database"
        New-Item -ItemType Directory -Force -Path database, storage\\logs, storage\\framework\\cache\\data, storage\\framework\\sessions, storage\\framework\\views, bootstrap\\cache | Out-Null
        if (-not (Test-Path "database\\database.sqlite")) { New-Item -ItemType File -Path "database\\database.sqlite" | Out-Null }
        & \$php artisan migrate --force

        Write-Host "-> tautan storage"
        & \$php artisan storage:link --force

        Write-Host "-> kebijakan root lisensi"
        & \$php artisan license:root-policy:seed

        # Runner DULU, baru daemon:sync — lihat catatan urutan di install.sh.
        Write-Host "-> runner"
        # Lihat catatan DLABSOS_RUNNER_LABEL di install.sh.
        \$runnerArgs = @()
        if (\$env:DLABSOS_RUNNER_LABEL) { \$runnerArgs += "--label=\$env:DLABSOS_RUNNER_LABEL" }
        if (\$env:DLABSOS_RUNNER_ADDR)  { \$runnerArgs += "--addr=\$env:DLABSOS_RUNNER_ADDR" }
        & \$php artisan runner:install @runnerArgs

        Write-Host "-> menunggu runner siap"
        \$token = "storage\\daemons\\drunner\\token"
        for (\$i = 0; \$i -lt 30; \$i++) {
            if ((Test-Path \$token) -and ((Get-Item \$token).Length -gt 0)) { break }
            Start-Sleep -Seconds 1
        }

        if ((Test-Path \$token) -and ((Get-Item \$token).Length -gt 0)) {
            Write-Host "-> daemon"
            & \$php artisan daemon:sync
        } else {
            Write-Warning "runner belum menulis token sesudah 30 detik — daemon:sync dilewati."
        }

        Write-Host ""
        Write-Host "Selesai. DLabsOS di http://127.0.0.1:{$port}"
        PS;

        file_put_contents($this->staging.'/install.ps1', $ps."\n");
    }

    public function tulisReadme(array $manifest, int $port): void
    {
        $catatan = $this->catatan
            ? "\n".implode("\n", array_map(fn ($c) => "- {$c}", $this->catatan))."\n"
            : "\n- Tak ada.\n";

        $isi = <<<MD
        # DLabsOS core — {$manifest['versi']} ({$manifest['os']}/{$manifest['arch']})

        Artefak rilis: pohon core yang sudah membawa dependency PHP & JS, aset ter-build,
        daemon terkompilasi, dan engine-nya sendiri. Pemasangan **mengonfigurasi**, tidak
        mengompilasi — tak ada `composer install`, `npm install`, `cargo`, atau `go build`
        di dalamnya.

        Commit: `{$manifest['commit']}` · PHP `{$manifest['php']}`

        ## Pasang

        ```bash
        ./install.sh
        ```

        Sesudahnya DLabsOS melayani `http://127.0.0.1:{$port}`.

        ## Apa yang dipasang ke OS

        **Satu** layanan: `drunnerd`, lewat launchd (macOS), unit systemd user (Linux),
        atau Task Scheduler (Windows). Semua proses lain — Octane, queue worker, listener
        P2P, Reverb, dan tiap daemon paket — dijalankan runner di bawahnya, dideklarasikan
        di `storage/daemons/drunner/units.d/`. Tak ada plist per-proses.

        ```
        storage/daemons/drunner/drunnerd status
        storage/daemons/drunner/drunnerd logs -n 200 app-http
        ```

        ## Engine yang dibawa

        - `frankenphp` — server HTTP **dan** PHP CLI (`./frankenphp php-cli artisan …`).
          Instalasi tak butuh PHP sistem.
        - `runtime/` — `node`, `npm-cli/`, `composer.phar`, plus shim `php`/`composer`/`npm`/`npx`.
          Dibutuhkan saat **memasang paket kiriman**: paket dikirim sebagai source, dan
          `PluginLifecycle` mengompilasinya di mesin tujuan. Langkah-langkahnya memanggil
          `composer`/`npm`/`php` telanjang lewat PATH, jadi shim itulah yang membuat
          instalasi ini tak menuntut satu pun toolchain sistem. Semuanya bekerja dari
          `vendor/` dan `node_modules/` yang sudah ada, jadi pemasangan paket tak menuntut
          jaringan.

        ## Batas yang diketahui
        {$catatan}
        - **venv daemon AI chat tidak ikut.** Virtualenv Python memuat path absolut di
          shebang dan `pyvenv.cfg`, jadi ia tak bisa direlokasi dengan jujur. `daemon:sync`
          membangunnya saat pasang kalau `python3` ada; tanpa itu `aichatd` tak menyala —
          dan ia memang tak aktif secara bawaan.
        - **Artefak ini khusus {$manifest['os']}/{$manifest['arch']}.** Daemon dikompilasi
          native dan engine-nya binary host; tak ada satu artefak yang melayani banyak OS.
        - **Instalasi kedua di satu mesin menuntut port & nama sendiri.** `p2pd` (3040),
          `metricsd` (3030), Reverb, dan runner (3034) memakai alamat tetap. Untuk
          menjalankannya berdampingan dengan instalasi lain, setel `DLABSOS_RUNNER_LABEL`
          dan `DLABSOS_RUNNER_ADDR` sebelum `./install.sh`, lalu geser port daemon di
          `.env`. Tanpa itu keempatnya crashloop karena alamatnya sudah dipakai.

        ## Windows

        Jalur Windows **ditulis tapi belum pernah diterbitkan atau diuji**. Yang sudah ada:
        deteksi server Octane (`config/octane.php` memilih RoadRunner di Windows),
        `install.ps1`, `WindowsServiceManager` (Task Scheduler), port Windows `drunnerd`,
        dan blok `"windows"` di manifest daemon.

        Yang dibutuhkan sesi Windows: mesin/runner Windows untuk merakit artefaknya,
        binary `rr.exe` RoadRunner di `runtime/`, PHP untuk Windows (FrankenPHP tak punya
        build Windows, jadi `frankenphp php-cli` tak tersedia di sana dan `install.ps1`
        jatuh ke `runtime/php.exe`), lalu verifikasi pendaftaran `schtasks`.

        MD;

        file_put_contents($this->staging.'/README.md', $isi);
    }

    // --- internal ---------------------------------------------------------

    private function jalankan(array $perintah, string $label, ?string $cwd = null, array $env = []): void
    {
        ($this->report)("  {$label}…");

        $hasil = Process::path($cwd ?? $this->staging)
            ->env($env)
            ->timeout(DaemonManager::BUILD_TIMEOUT_SECONDS)
            ->run($perintah);

        if (! $hasil->successful()) {
            throw new RuntimeException("{$label} gagal:\n".trim($hasil->errorOutput() ?: $hasil->output()));
        }
    }

    private function catat(string $pesan): void
    {
        $this->catatan[] = $pesan;
        ($this->report)("  <comment>catatan</comment>: {$pesan}");
    }
}
