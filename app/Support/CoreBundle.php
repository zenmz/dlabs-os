<?php

namespace App\Support;

use App\Support\Daemon\BuildTarget;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/** Builds the release artifact in a staging copy; the working tree is only read, never written. */
class CoreBundle
{
    /** Root files included; `.env` is created by the installer from .env.example. */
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

    /** Root dirs included; `plugins`/`widgets` are filtered by ProtectedPackage, `storage` is created empty. */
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

    /** Relative path patterns never included in any directory; `Tests` stays out so artifacts never ship the suite. */
    private const EXCLUDE = [
        '.git', '.DS_Store', '.gitignore', '.gitattributes',
        'Tests', 'tests', '__pycache__', 'node_modules', '.venv', 'target',
        'bootstrap/cache',
        'public/build',
        'public/hot',
        'daemons/p2p/fixture',
        'daemons/p2p/presence-worker',
        'daemons/drunner/fixture',
        // Repo dropins are never copied here: only those with a counterpart in staging ship, via salinDropinRepo().
        'daemons/drunner/units.d',
    ];

    private const EXCLUDE_SUFFIX = ['.sqlite', '.sqlite-journal', '.log'];

    /** `.env.example` keys holding real credentials; blanked before shipping. */
    private const ENV_RAHASIA = ['UNSPLASH_ACCESS_KEY'];

    /** Octane admin port; same value as the container path (.deploy/docker/supervisord.conf). */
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

    /** OS + arch of this machine, spelled as used in artifact names. */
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

    /** @return list<string> boundary notes hit while assembling (go into the artifact README) */
    public function catatan(): array
    {
        return $this->catatan;
    }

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
                // Same criterion as the image and the uninstall guard: one marker, not a name list.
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

    /** Blank real credentials in the shipped `.env.example` (it holds a live Unsplash key). */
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
            $this->catat('Credentials blanked in the artifact .env.example ('.implode(', ', $dikosongkan)
                .'); fill them in .env if the feature is needed.');
        }
    }

    /** storage/ is never copied (logs, DB, case data); only the empty skeleton the framework needs is created. */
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

            // Symlinks never ship: public/storage points at an absolute path on the assembling machine.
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

    /** Excluded when any path SEGMENT matches EXCLUDE or the relative path matches exactly; not str_contains. */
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

        // Exec bit must survive, or artisan and daemon binaries fail with "permission denied" on the user machine.
        chmod($tujuan, fileperms($sumber) & 0777);

        // Keep mtime: copy() stamps now, which would defeat cargo's target/ cache (see cacheDaemon() in CoreBundleCommand).
        if (($mtime = @filemtime($sumber)) !== false) {
            @touch($tujuan, $mtime);
        }
    }

    /**
        /** @param  list<string>  $php  PHP interpreter argv prefix (two elements for `frankenphp php-cli`) */
    public function pasangDependency(array $php, string $composer): void
    {
        // --no-scripts then discover manually: composer derives `@php` from PHP_BINARY, which is empty under `frankenphp php-cli`.
        $this->jalankan(
            [...$php, $composer, 'install', '--no-dev', '--no-interaction', '--prefer-dist', '--optimize-autoloader', '--no-scripts'],
            'composer install',
        );

        $this->jalankan([...$php, $this->staging.'/artisan', 'package:discover'], 'package:discover');
    }

    /** Build with the HOST node first, then swap node_modules to the target's native bindings; keeps the vite fonts cache so user-side builds need no internet. */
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

        ($this->report)('  swap node_modules to bindings for '.$this->sasaran);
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

    /** Builds each manifest-declared daemon inside staging via its artisan, not this process's DaemonManager. */
    /** @param  list<string>  $php  PHP interpreter argv prefix; see pasangDependency() */
    /** Compile-cache folder name, keyed by target, rustc version and Cargo.lock; a mismatch starts cold. */
    public function kunciCacheDaemon(string $rustc): string
    {
        $lock = base_path('daemons/p2p/Cargo.lock');

        return $this->sasaran.'-'.substr(hash('sha256', $rustc.'|'.(is_file($lock) ? (string) hash_file('sha256', $lock) : '')), 0, 16);
    }

    /**
     * @param  list<string>  $php
     * @param  string|null  $cache  persistent `target/` folder for this assembly, or null
     */
    public function bangunDaemon(array $php, ?string $cache = null): void
    {
        // Temporary .env so staging artisan can boot; it must be removed again or every install shares one APP_KEY.
        $env = $this->staging.'/.env';
        $sementara = ! is_file($env);

        if ($sementara) {
            copy($this->staging.'/.env.example', $env);
        }

        $this->pasangCacheDaemon($cache);

        try {
            // Python daemons are skipped: their venv does not ship and the bundler image's Python may be too old.
            $this->jalankan(
                [...$php, $this->staging.'/artisan', 'daemon:build', '--force', '--lewati-runtime=python', '--target='.$this->sasaran],
                'daemon:build',
            );
        } finally {
            if ($sementara && is_file($env)) {
                unlink($env);
            }

            // Also restored on build failure: partial results still speed up the next assembly.
            $this->simpanCacheDaemon($cache);
        }
    }

    /** Moves the cached `target/` (daemons/p2p only, hundreds of MB) into staging; moved rather than copied. */
    private function pasangCacheDaemon(?string $cache): void
    {
        if ($cache === null || ! is_dir($cache)) {
            return;
        }

        $target = $this->staging.'/daemons/p2p/target';

        if (is_dir($target)) {
            $this->hapusDirektori($target);
        }

        if (@rename($cache, $target)) {
            ($this->report)('  cache kompilasi dipakai: '.$cache);

            return;
        }

        $this->catat("Compile cache {$cache} could not be moved into staging (different filesystem?); this assembly compiles from scratch.");
    }

    /** Return `target/` to the cache; a failed move only makes the next build slower. */
    private function simpanCacheDaemon(?string $cache): void
    {
        $target = $this->staging.'/daemons/p2p/target';

        if ($cache === null || ! is_dir($target)) {
            return;
        }

        if (is_dir($cache)) {
            $this->hapusDirektori($cache);
        }

        if (! is_dir(dirname($cache))) {
            mkdir(dirname($cache), 0755, true);
        }

        if (! @rename($target, $cache)) {
            $this->catat("Compile cache could not be saved to {$cache}; the next assembly compiles from scratch.");
        }
    }

    /** @return list<string> relative paths removed (.venv and bootstrap cache are machine-specific) */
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
            $this->catat('The Python venv is not in the artifact: its absolute paths are tied to the assembling machine. '
                .'`daemon:sync` rebuilds it at install time if python3 exists.');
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

    /** drunnerd is built separately: its manifest has no "daemon" block so it is not discovered as a unit. */
    public function bangunRunner(): void
    {
        $keluaran = $this->staging.'/storage/daemons/drunner/drunnerd'.$this->sasaran->exe();

        if (! is_dir(dirname($keluaran))) {
            mkdir(dirname($keluaran), 0755, true);
        }

        // GOOS/GOARCH via env like other daemons; drunnerd is pure Go, so cross-arch needs no linker.
        $this->jalankan(
            ['go', 'build', '-o', $keluaran, '.'],
            'go build drunnerd',
            $this->staging.'/daemons/drunner',
            $this->sasaran->env(),
        );
    }

    /** Interpreter versions whose wheels ship; others fail to install because PIP_NO_INDEX blocks the network. */
    private const PYTHON_ABI = ['3.11', '3.12', '3.13'];

    /** @param  list<string>|null  $pip  assembler pip argv, or null when pip is missing */
    public function tanamWheelPython(?array $pip): void
    {
        $requirements = $this->requirementsPython();

        if ($requirements === []) {
            return;
        }

        // null = disabled by the operator or pip missing; both yield the same artifact, so the note states the effect.
        if ($pip === null) {
            $this->catat('Python wheels are not in this artifact: installing Python daemons will need the network.');

            return;
        }

        $platform = $this->platformWheel();

        if ($platform === []) {
            $this->catat("No wheel tags for {$this->sasaran}: Python wheels are not included.");

            return;
        }

        $dir = $this->staging.'/runtime/pywheels';
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }

        $gagal = [];

        foreach ($requirements as $req) {
            foreach (self::PYTHON_ABI as $abi) {
                // No --no-cache-dir: the pip HTTP cache keeps the second assembly from re-downloading ~100 MB.
                $argv = [...$pip, 'download', '--only-binary=:all:',
                    '--python-version', $abi, '--implementation', 'cp', '--dest', $dir];

                foreach ($platform as $tag) {
                    $argv[] = '--platform';
                    $argv[] = $tag;
                }

                $hasil = Process::path($this->staging)
                    ->timeout(DaemonManager::BUILD_TIMEOUT_SECONDS)
                    ->run([...$argv, '-r', $req]);

                if (! $hasil->successful()) {
                    $gagal[] = basename(dirname($req))." (python {$abi})";
                }
            }
        }

        // Failures are reported, not fatal: a daemon without wheels is disabled by default anyway.
        if ($gagal) {
            $this->catat('Python wheels incomplete for: '.implode(', ', array_unique($gagal))
                .'. Those daemons will FAIL to build on the user machine (PIP_NO_INDEX blocks the network).');
        }

        $berkas = glob($dir.'/*') ?: [];
        $mb = round(array_sum(array_map(fn (string $f) => (int) filesize($f), $berkas)) / 1048576, 1);

        ($this->report)('  Python wheels: '.count($berkas)." files, {$mb} MB, for python ".implode('/', self::PYTHON_ABI));

        $this->catat("Python wheels add {$mb} MB to this artifact (disable with --tanpa-wheel-python). "
            .'Python daemons still need python3 on the user machine; the wheels only remove the network requirement.');
    }

    /** @return list<string> requirements.txt of each Python daemon in staging, found via manifest `runtime: python` */
    private function requirementsPython(): array
    {
        $hasil = [];

        foreach (glob($this->staging.'/{plugins,widgets}/*/manifest.json', GLOB_BRACE) ?: [] as $path) {
            $manifest = json_decode((string) file_get_contents($path), true);

            if (! is_array($manifest)) {
                continue;
            }

            $blok = array_merge(
                isset($manifest['daemon']) ? [($manifest['slug'] ?? basename(dirname($path))) => $manifest['daemon']] : [],
                array_column($manifest['daemons'] ?? [], null, 'name'),
            );

            foreach ($blok as $slug => $config) {
                if (($config['runtime'] ?? null) !== 'python') {
                    continue;
                }

                $req = dirname($path)."/daemon/{$slug}/requirements.txt";

                if (is_file($req)) {
                    $hasil[] = $req;
                }
            }
        }

        return $hasil;
    }

    /** @return list<string> wheel platform tags; manylinux has several spellings and pip matches tags literally */
    private function platformWheel(): array
    {
        return match ("{$this->sasaran->os}-{$this->sasaran->arch}") {
            'linux-amd64' => ['manylinux2014_x86_64', 'manylinux_2_17_x86_64', 'manylinux_2_28_x86_64'],
            'linux-arm64' => ['manylinux2014_aarch64', 'manylinux_2_17_aarch64', 'manylinux_2_28_aarch64'],
            'darwin-arm64' => ['macosx_11_0_arm64', 'macosx_12_0_arm64'],
            'darwin-amd64' => ['macosx_10_9_x86_64', 'macosx_11_0_x86_64'],
            'windows-amd64' => ['win_amd64'],
            default => [],
        };
    }

    /** Bundle FrankenPHP (also the PHP CLI), node/npm/composer for installing shipped packages.
     *
     * @param  array{frankenphp: ?string, node: ?string, npmLib: ?string, composer: ?string}  $sumber
     */
    public function tanamRuntime(array $sumber): void
    {
        $runtime = $this->staging.'/runtime';
        if (! is_dir($runtime)) {
            mkdir($runtime, 0755, true);
        }

        // Octane looks for the FrankenPHP binary at the install root; moving it makes octane:start download its own copy.
        if ($sumber['frankenphp'] && is_file($sumber['frankenphp'])) {
            $this->salinBerkas($sumber['frankenphp'], $this->staging.'/frankenphp');
            chmod($this->staging.'/frankenphp', 0755);
        } elseif ($this->sasaran->os !== 'windows') {
            $this->catat('FrankenPHP engine NOT included: the install will need a system PHP.');
        }

        // Windows ships the official PHP as a whole folder (php.exe needs its DLLs and ext/), plus rr.exe as the Octane server.
        if (($sumber['phpDir'] ?? null) && is_dir($sumber['phpDir'])) {
            $this->salinDirektori($sumber['phpDir'], $runtime, 'runtime', saring: false);
        }

        if (($sumber['rr'] ?? null) && is_file($sumber['rr'])) {
            $this->salinBerkas($sumber['rr'], $this->staging.'/rr'.$this->sasaran->exe());
            chmod($this->staging.'/rr'.$this->sasaran->exe(), 0755);
        } elseif ($this->sasaran->os === 'windows') {
            $this->catat('rr (RoadRunner) NOT included: Octane has no server in this Windows artifact.');
        }

        if ($sumber['node'] && is_file($sumber['node'])) {
            $this->salinBerkas($sumber['node'], $runtime.'/node'.$this->sasaran->exe());
            chmod($runtime.'/node'.$this->sasaran->exe(), 0755);
        } else {
            $this->catat('node binary NOT included: installing shipped packages will fail on machines without node.');
        }

        if ($sumber['npmLib'] && is_dir($sumber['npmLib'])) {
            // No filter: the npm tree contains its own node_modules, which is in the exclusion list.
            $this->salinDirektori($sumber['npmLib'], $runtime.'/npm-cli', 'runtime/npm-cli', saring: false);
        } else {
            $this->catat('npm NOT included: see the node note above.');
        }

        if ($sumber['composer'] && is_file($sumber['composer'])) {
            $this->salinBerkas($sumber['composer'], $runtime.'/composer.phar');
        } else {
            $this->catat('composer NOT included: `composer dump-autoload` at package install will need a system composer.');
        }

        $this->tulisShim($runtime);
    }

    /** php/composer/npm shims in runtime/: PluginLifecycle runs them as bare PATH commands, which bundled installs lack. */
    private function tulisShim(string $runtime): void
    {
        if ($this->sasaran->os === 'windows') {
            $this->tulisShimWindows($runtime);

            return;
        }

        // $0 locates the install root; no absolute path may be baked in.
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

    /** Windows counterpart: .cmd shims; root derives from %~dp0 and PHP is runtime\php.exe (no FrankenPHP on Windows). */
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
            // PHP version the artifact carries, not the assembler's; they differ on cross-arch builds.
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

    /** Daemon binaries actually present in the artifact, read from disk. */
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

    /** sha256 of the files that prove integrity (engine and daemon binaries), not the whole tree. */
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

        return $hasil->successful() ? trim($hasil->output()) : 'unknown';
    }

    /** @return string artifact path */
    public function arsipkan(string $out, string $nama): string
    {
        if (! is_dir($out)) {
            mkdir($out, 0755, true);
        }

        // Archive format follows the TARGET, not the assembler: the Windows zip is built on Linux.
        if ($this->sasaran->os === 'windows') {
            return $this->arsipkanZip($out, $nama);
        }

        // gzip, not zstd: tar and gzip exist on fresh Debian/Ubuntu/Rocky/Alpine while zstd and xz do not.
        $ext = 'tar.gz';
        $artefak = rtrim($out, '/')."/{$nama}.{$ext}";

        // Staging dir is already named like the artifact (caller guarantees), so `tar -C parent name` yields one wrapper folder.
        if (basename($this->staging) !== $nama) {
            throw new RuntimeException('Staging name must equal the artifact name: '.basename($this->staging)." != {$nama}");
        }

        $hasil = Process::timeout(3600)->run(['sh', '-c', sprintf(
            'tar -czf %s -C %s %s',
            escapeshellarg($artefak),
            escapeshellarg(dirname($this->staging)),
            escapeshellarg($nama),
        )]);

        if (! $hasil->successful()) {
            throw new RuntimeException('Archiving failed: '.trim($hasil->errorOutput() ?: $hasil->output()));
        }

        return $artefak;
    }

    private function arsipkanZip(string $out, string $nama): string
    {
        $artefak = rtrim($out, '/')."/{$nama}.zip";

        $zip = new \ZipArchive;
        if ($zip->open($artefak, \ZipArchive::CREATE | \ZipArchive::OVERWRITE) !== true) {
            throw new RuntimeException("Could not create {$artefak}");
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

    /** Sidecar dropins live in the artifact, not the repo: committed ones would start a second Octane on port 5758 on dev machines. */
    public function tulisDropinSidecar(int $port): void
    {
        $dir = $this->staging.'/storage/daemons/drunner/units.d';
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }

        $php = [...$this->argvPhpArtefak(), '{ROOT}/artisan'];

        $unit = [
            'app-http' => [
                'name' => 'DLabsOS — Octane (HTTP)',
                // --admin-port required: without it `octane:start --server=frankenphp` exits "Unable to determine admin port" and the unit crashloops.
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
                'description' => 'Laravel sidecar generated by core:bundle. In a bundled install drunnerd is the only process supervisor; no per-process plist/unit besides the runner itself.',
                // HOME required: Caddy warns "unable to determine directory for user configuration" and writes to cwd without it.
                'daemon' => array_merge(['name' => $slug, 'cwd' => '{ROOT}', 'env' => ['HOME' => '{HOME}']], $spec),
            ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n");
        }
    }

    /**
     * Ships repo `units.d` dropins that apply to the artifact: not `"bundle": false`, artisan command present in staging; PHP argv is rewritten.
     *
     * @param  list<string>  $php  PHP argv for querying staging artisan
     */
    public function salinDropinRepo(array $php): void
    {
        $sumber = glob(base_path('daemons/drunner/units.d/*.json')) ?: [];

        if ($sumber === []) {
            return;
        }

        $dir = $this->staging.'/storage/daemons/drunner/units.d';
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }

        $tersedia = null;

        foreach ($sumber as $path) {
            $dropin = json_decode((string) file_get_contents($path), true);

            if (! is_array($dropin)) {
                throw new RuntimeException("Repo dropin is not readable as JSON: {$path}");
            }

            $nama = basename($path);

            if (($dropin['bundle'] ?? true) === false) {
                $this->catat("Dropin {$nama} not in the artifact: it declares `bundle: false`.");

                continue;
            }

            $perintah = $this->perintahArtisan($dropin['daemon']['program'] ?? []);

            if ($perintah !== null) {
                $tersedia ??= $this->perintahArtisanStaging($php);

                if (! in_array($perintah, $tersedia, true)) {
                    $this->catat("Dropin {$nama} not in the artifact: `{$perintah}` is absent from the artifact tree.");

                    continue;
                }
            }

            unset($dropin['bundle']);

            // Rewrite only if present: writing `program` into a dropin without a daemon block creates a broken unit.
            if (isset($dropin['daemon']['program'])) {
                $dropin['daemon']['program'] = $this->argvArtefak($dropin['daemon']['program']);
            }

            file_put_contents(
                $dir.'/'.$nama,
                json_encode($dropin, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n",
            );
        }

        $this->bersihkanCacheBootstrap();
    }

    /** Drop discovery caches rewritten by booting staging artisan (runs after pangkasSisaBuild()). */
    private function bersihkanCacheBootstrap(): void
    {
        foreach (glob($this->staging.'/bootstrap/cache/*.php') ?: [] as $berkas) {
            unlink($berkas);
        }
    }

    /**
     * The argument after `artisan` (units may carry flags), or null.
     *
     * @param  array<int, mixed>  $program
     */
    private function perintahArtisan(array $program): ?string
    {
        foreach ($program as $i => $arg) {
            if (is_string($arg) && str_ends_with($arg, 'artisan')) {
                $berikut = $program[$i + 1] ?? null;

                return is_string($berikut) && $berikut !== '' && ! str_starts_with($berikut, '-')
                    ? $berikut
                    : null;
            }
        }

        return null;
    }

    /**
     * Artisan commands in the STAGING tree, where non-bundled packages are absent.
     *
     * @param  list<string>  $php
     * @return list<string>
     */
    private function perintahArtisanStaging(array $php): array
    {
        $hasil = Process::path($this->staging)
            ->timeout(DaemonManager::BUILD_TIMEOUT_SECONDS)
            ->run([...$php, $this->staging.'/artisan', 'list', '--raw']);

        if (! $hasil->successful()) {
            throw new RuntimeException("artisan list failed in staging:\n".trim($hasil->errorOutput() ?: $hasil->output()));
        }

        $perintah = [];

        foreach (preg_split('/\R/', $hasil->output()) ?: [] as $baris) {
            if (preg_match('/^\s*(\S+)/', $baris, $m)) {
                $perintah[] = $m[1];
            }
        }

        return $perintah;
    }

    /**
     * Replace the leading PHP interpreter (bare `php` or a path ending in php/php.exe) with the artifact's.
     *
     * @param  array<int, mixed>  $program
     * @return list<string>
     */
    private function argvArtefak(array $program): array
    {
        $argv = array_values(array_map(strval(...), $program));

        if ($argv === []) {
            return $argv;
        }

        $awal = basename(str_replace('\\', '/', $argv[0]));

        if ($awal === 'php' || $awal === 'php.exe') {
            array_shift($argv);
            $argv = [...$this->argvPhpArtefak(), ...$argv];
        }

        return $argv;
    }

    /**
     * How the artifact invokes its own PHP: php.exe on Windows, FrankenPHP elsewhere.
     *
     * @return list<string>
     */
    private function argvPhpArtefak(): array
    {
        return $this->sasaran->os === 'windows'
            ? ['{ROOT}/runtime/php.exe']
            : ['{ROOT}/frankenphp', 'php-cli'];
    }

    /** Integrity checker run by the installer first: compares extracted files with MANIFEST.json sha256 (integrity, not provenance); PHP because sha256sum varies per OS. */
    public function tulisPemeriksaKeutuhan(): void
    {
        $runtime = $this->staging.'/runtime';

        if (! is_dir($runtime)) {
            mkdir($runtime, 0755, true);
        }

        file_put_contents($runtime.'/periksa-keutuhan.php', <<<'PHP'
        <?php
        // Generated by core:bundle; compares extracted files with the sha256 in MANIFEST.json (engine and daemon binaries only).

        $akar = dirname(__DIR__);
        $manifest = json_decode((string) @file_get_contents($akar.'/MANIFEST.json'), true);

        if (! is_array($manifest) || ! is_array($manifest['sha256'] ?? null)) {
            fwrite(STDERR, "MANIFEST.json is unreadable; this artifact cannot be checked.\n");
            exit(1);
        }

        $rusak = [];

        foreach ($manifest['sha256'] as $rel => $harapan) {
            $path = $akar.'/'.$rel;

            if (! is_file($path)) {
                $rusak[] = "{$rel}: hilang";

                continue;
            }

            if (hash_file('sha256', $path) !== $harapan) {
                $rusak[] = "{$rel}: isinya berbeda";
            }
        }

        if ($rusak) {
            fwrite(STDERR, "Artifact is not intact:\n  ".implode("\n  ", $rusak)."\n");
            exit(1);
        }

        printf("integrity: %d files match MANIFEST.json\n", count($manifest['sha256']));
        PHP);
    }

    /** Installer shipped with the artifact: configures only, never compiles. */
    public function tulisInstaller(int $port): void
    {
        $sh = <<<SH
        #!/usr/bin/env bash
        # DLabsOS install from the release artifact; no build steps by design.
        set -euo pipefail

        AKAR="\$(cd "\$(dirname "\${BASH_SOURCE[0]}")" && pwd)"
        cd "\$AKAR"

        PHP="\$AKAR/frankenphp php-cli"
        [ -x "\$AKAR/frankenphp" ] || { echo "frankenphp is missing from this artifact." >&2; exit 1; }

        echo "→ artifact integrity"
        # Integrity only (a truncated extract); provenance is checked by `core:bundle-verify`.
        \$PHP runtime/periksa-keutuhan.php

        echo "→ .env"
        # env:init is idempotent: configured values are never overwritten, so re-running does not rotate credentials.
        \$PHP artisan env:init --port={$port}
        grep -q '^APP_KEY=base64:' .env || \$PHP artisan key:generate --force --ansi

        echo "→ package discovery"
        # bootstrap/cache ships empty: a stale discovery manifest from the assembling machine fails silently.
        \$PHP artisan package:discover

        echo "→ database"
        mkdir -p database storage/framework/{cache/data,sessions,views} storage/logs bootstrap/cache
        [ -f database/database.sqlite ] || touch database/database.sqlite
        \$PHP artisan migrate --force

        echo "→ storage link"
        # public/storage does not ship (absolute-path symlink); created here for THIS install.
        \$PHP artisan storage:link --force

        echo "→ license root policy"
        \$PHP artisan license:root-policy:seed

        echo "→ runner"
        # DLABSOS_RUNNER_LABEL/ADDR only for a side-by-side second install; otherwise the descriptor and address collide.
        # `if`, not `[ … ] && …`: under `set -e` that form aborts the script when the test fails.
        LABEL_ARG=""
        if [ -n "\${DLABSOS_RUNNER_LABEL:-}" ]; then
            LABEL_ARG="--label=\$DLABSOS_RUNNER_LABEL"
        fi
        if [ -n "\${DLABSOS_RUNNER_ADDR:-}" ]; then
            LABEL_ARG="\$LABEL_ARG --addr=\$DLABSOS_RUNNER_ADDR"
            # Laravel reaches the runner via services.drunner.url, so it must follow the runner address.
            # No `sed -i`: BSD (macOS) and GNU (Linux) differ in its arguments.
            grep -v '^DRUNNER_URL=' .env > .env.baru || true
            printf 'DRUNNER_URL=http://%s\\n' "\$DLABSOS_RUNNER_ADDR" >> .env.baru
            mv .env.baru .env
        fi

        # Must run BEFORE daemon:sync: without a live runner it writes per-daemon plists that drunnerd then refuses to adopt.
        \$PHP artisan runner:install \$LABEL_ARG

        echo "→ waiting for the runner"
        # App\Support\Runner reads this token to decide the machine has a runner; daemon:sync must not race its write.
        TOKEN="storage/daemons/drunner/token"
        # `if`, not `[ … ] && break`: under `set -e` that form aborts on the first iteration without a token.
        for _ in \$(seq 1 30); do
            if [ -s "\$TOKEN" ]; then break; fi
            sleep 1
        done

        if [ -s "\$TOKEN" ]; then
            echo "→ daemon"
            # Artifacts are prebuilt, so only units not shipped (aichatd venv) are built; registration is deferred to the runner.
            \$PHP artisan daemon:sync || echo "  (some daemons reported problems; see above)"
        else
            echo "  runner did not write its token within 30 seconds; daemon:sync SKIPPED." >&2
            echo "  Running it now would write plists that make the runner refuse those units." >&2
            echo "  Check: storage/daemons/drunner/drunnerd status" >&2
        fi

        echo
        echo "Done. DLabsOS at http://127.0.0.1:{$port}"
        echo "Process state: storage/daemons/drunner/drunnerd status"
        SH;

        file_put_contents($this->staging.'/install.sh', $sh."\n");
        chmod($this->staging.'/install.sh', 0755);

        // Windows path is written alongside the others to keep them in sync; never run on a real Windows machine yet (see artifact README).
        $ps = <<<PS
        # DLabsOS install from the release artifact (Windows); untested on Windows, see the artifact README.
        \$ErrorActionPreference = "Stop"
        Set-Location \$PSScriptRoot

        \$php = @("\$PSScriptRoot\\runtime\\php.exe")
        if (Test-Path "\$PSScriptRoot\\frankenphp.exe") { \$php = @("\$PSScriptRoot\\frankenphp.exe", "php-cli") }

        Write-Host "-> artifact integrity"
        & \$php runtime\\periksa-keutuhan.php

        Write-Host "-> .env"
        & \$php artisan env:init --port={$port}
        if (-not (Select-String -Path ".env" -Pattern '^APP_KEY=base64:' -Quiet)) {
            & \$php artisan key:generate --force
        }

        Write-Host "-> package discovery"
        & \$php artisan package:discover

        Write-Host "-> database"
        New-Item -ItemType Directory -Force -Path database, storage\\logs, storage\\framework\\cache\\data, storage\\framework\\sessions, storage\\framework\\views, bootstrap\\cache | Out-Null
        if (-not (Test-Path "database\\database.sqlite")) { New-Item -ItemType File -Path "database\\database.sqlite" | Out-Null }
        & \$php artisan migrate --force

        Write-Host "-> storage link"
        try {
            & \$php artisan storage:link --force
        } catch {
            Write-Warning "Creating the storage symbolic link failed. On Windows, enable Developer Mode in Windows Settings or run PowerShell as Administrator."
        }

        Write-Host "-> license root policy"
        & \$php artisan license:root-policy:seed

        # Runner before daemon:sync, as in install.sh.
        Write-Host "-> runner"
        \$runnerArgs = @()
        if (\$env:DLABSOS_RUNNER_LABEL) { \$runnerArgs += "--label=\$env:DLABSOS_RUNNER_LABEL" }
        if (\$env:DLABSOS_RUNNER_ADDR)  { \$runnerArgs += "--addr=\$env:DLABSOS_RUNNER_ADDR" }
        & \$php artisan runner:install @runnerArgs

        Write-Host "-> waiting for the runner"
        \$token = "storage\\daemons\\drunner\\token"
        for (\$i = 0; \$i -lt 30; \$i++) {
            if ((Test-Path \$token) -and ((Get-Item \$token).Length -gt 0)) { break }
            Start-Sleep -Seconds 1
        }

        if ((Test-Path \$token) -and ((Get-Item \$token).Length -gt 0)) {
            Write-Host "-> daemon"
            & \$php artisan daemon:sync
        } else {
            Write-Warning "runner did not write its token within 30 seconds; daemon:sync skipped."
        }

        Write-Host ""
        Write-Host "Done. DLabsOS at http://127.0.0.1:{$port}"
        PS;

        file_put_contents($this->staging.'/install.ps1', $ps."\n");
    }

    public function tulisReadme(array $manifest, int $port): void
    {
        $catatan = $this->catatan
            ? "\n".implode("\n", array_map(fn ($c) => "- {$c}", $this->catatan))."\n"
            : "\n- None.\n";

        $isi = <<<MD
        # DLabsOS core — {$manifest['versi']} ({$manifest['os']}/{$manifest['arch']})

        Release artifact: the core tree with PHP and JS dependencies, built assets,
        compiled daemons, and its own engine. Installing **configures** and never
        compiles: there is no `composer install`, `npm install`, `cargo`, or `go build`.

        Commit: `{$manifest['commit']}` · PHP `{$manifest['php']}`

        ## Install

        ```bash
        ./install.sh
        ```

        Afterwards DLabsOS serves `http://127.0.0.1:{$port}`.

        ## What gets installed into the OS

        **One** service: `drunnerd`, via launchd (macOS), a systemd user unit (Linux),
        or Task Scheduler (Windows). Every other process (Octane, queue worker, P2P
        listener, Reverb, and each package daemon) is run by the runner, declared in
        `storage/daemons/drunner/units.d/`. There are no per-process plists.

        ```
        storage/daemons/drunner/drunnerd status
        storage/daemons/drunner/drunnerd logs -n 200 app-http
        ```

        ## Bundled engine

        - `frankenphp`: HTTP server **and** PHP CLI (`./frankenphp php-cli artisan …`).
          The install needs no system PHP.
        - `runtime/`: `node`, `npm-cli/`, `composer.phar`, plus `php`/`composer`/`npm`/`npx` shims.
          Needed when **installing shipped packages**: packages ship as source and
          `PluginLifecycle` compiles them on the target machine. Its steps call bare
          `composer`/`npm`/`php` through PATH, so the shims keep this install free of any
          system toolchain. Everything works from the existing `vendor/` and
          `node_modules/`, so installing a package needs no network.

        ## Known limits
        {$catatan}
        - **The AI chat daemon venv is not shipped; its wheels are.** A Python virtualenv holds
          absolute paths in shebangs and `pyvenv.cfg`, so it cannot be relocated honestly.
          `daemon:sync` builds it at install time from `runtime/pywheels/`: no network,
          but `python3` is still required, and only versions 3.11/3.12/3.13 have wheels
          bundled. Other interpreters fail with "No matching distribution found" instead of
          pulling from the network; this is deliberate. `aichatd` is disabled by default.
        - **Integrity is checked, provenance is not.** `install.sh` runs
          `runtime/periksa-keutuhan.php`, which compares files with the sha256 in this
          artifact's own `MANIFEST.json`. That catches a truncated extract, NOT a swapped
          artifact. Provenance needs `core:bundle-verify` on a machine that already holds
          the RootPolicy.
        - **This artifact is {$manifest['os']}/{$manifest['arch']} only.** Daemons are compiled
          natively and the engine is a host binary; no single artifact serves several OSes.
        - **A second install on one machine needs its own ports and names.** `p2pd` (3040),
          `metricsd` (3030), Reverb, and the runner (3034) use fixed addresses. To run
          alongside another install, set `DLABSOS_RUNNER_LABEL` and
          `DLABSOS_RUNNER_ADDR` before `./install.sh`, then shift the daemon ports in
          `.env`. Otherwise all four crashloop because the addresses are taken.

        ## Windows

        The Windows path is **written but never published or tested**. What exists:
        Octane server detection (`config/octane.php` picks RoadRunner on Windows),
        `install.ps1`, `WindowsServiceManager` (Task Scheduler), the Windows port of
        `drunnerd`, and the `"windows"` block in daemon manifests.

        A Windows session needs: a Windows machine/runner to assemble the artifact,
        the RoadRunner `rr.exe` binary in `runtime/`, PHP for Windows (FrankenPHP has no
        Windows build, so `frankenphp php-cli` is unavailable there and `install.ps1`
        falls back to `runtime/php.exe`), then verification of the `schtasks` registration.

        MD;

        file_put_contents($this->staging.'/README.md', $isi);
    }

    private function jalankan(array $perintah, string $label, ?string $cwd = null, array $env = []): void
    {
        ($this->report)("  {$label}…");

        $hasil = Process::path($cwd ?? $this->staging)
            ->env($env)
            ->timeout(DaemonManager::BUILD_TIMEOUT_SECONDS)
            ->run($perintah);

        if (! $hasil->successful()) {
            throw new RuntimeException("{$label} failed:\n".trim($hasil->errorOutput() ?: $hasil->output()));
        }
    }

    private function catat(string $pesan): void
    {
        $this->catatan[] = $pesan;
        ($this->report)("  <comment>catatan</comment>: {$pesan}");
    }
}
