<?php

namespace App\Support;

use App\Support\Daemon\BuildTarget;
use App\Support\Daemon\LaunchdServiceManager;
use App\Support\Daemon\ServiceManager;
use App\Support\Daemon\SystemdServiceManager;
use App\Support\Daemon\WindowsServiceManager;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Kelola daemon eksternal yang "dimiliki" widget (mis. metricsd Go, aichatd Python).
 *
 * Kontrak: tiap paket yang butuh daemon mendeklarasikannya di manifest.json-nya →
 * blok "daemon" (runtime/build/program/…). Source daemon hidup di dalam paket,
 * {paket}/daemon/{slugDaemon}/ (tracked, ikut widget:pack). Artefak build & runtime
 * (binary/venv/socket/db) di storage/daemons/{slugDaemon}/ (per-mesin, gitignored).
 *
 * Auto-detect = derivasi: himpunan daemon-yang-jalan ditarik dari himpunan widget terpasang
 * yang punya blok "daemon". sync() merekonsiliasi service-manager OS (launchd/systemd/Task
 * Scheduler — lihat App\Support\Daemon\ServiceManager) dengan himpunan itu — dipicu otomatis
 * oleh widget:install/uninstall & RebuildAssetsJob, bukan command manual.
 *
 * Token yang di-substitusi saat render: {ROOT}=base_path, {SOURCE}=source daemon
 * (lihat sourceFor()), {RUNTIME}=storage/daemons/{slug}, {HOME}, {UID}.
 */
class DaemonManager
{
    /** Nama blok penimpaan per-OS di dalam blok daemon manifest. */
    private const OS_VARIANT_KEY = 'windows';

    /** @var array<string, string>|null slug daemon => direktori source, diisi discover() */
    private ?array $sourceMap = null;

    private ServiceManager $serviceManager;

    public function __construct(?ServiceManager $serviceManager = null)
    {
        $this->serviceManager = $serviceManager ?? match (PHP_OS_FAMILY) {
            'Windows' => new WindowsServiceManager,
            'Linux' => new SystemdServiceManager,
            default => new LaunchdServiceManager,
        };
    }

    /**
     * Semua widget/plugin terpasang yang mendeklarasikan blok "daemon" (tunggal) dan/atau
     * "daemons" (jamak — array config, tiap entri WAJIB field "name" sendiri sebagai slug
     * daemon-nya). Satu manifest plugin/widget bisa punya keduanya sekaligus (mis. DCode:
     * "daemon" = termd lama, "daemons" = [dcode-agent] baru, Fase 3) — dua daemon berbeda
     * dari satu paket yang sama, masing-masing dapat path/label independen berbasis
     * slug-nya sendiri (bukan slug plugin pemiliknya).
     *
     * Sekalian mengisi sourceMap: {SOURCE} tak bisa diturunkan dari slug saja sejak
     * source daemon paket tinggal di dalam foldernya sendiri.
     *
     * @return array<string, array> slug daemon => config (mentah, token belum disubstitusi)
     */
    public function discover(): array
    {
        $daemons = [];
        $sources = [];

        // Daemon bisa dideklarasikan oleh widget, plugin, MAUPUN core (manifest di
        // daemons/{slug}/manifest.json — tanpa paket pemilik). Daemon core (mis. p2pd) tak
        // punya widget/plugin pemilik → tak pernah ke-sweep orphan → efektif "bawaan, tak
        // bisa di-uninstall".
        $manifestGlobs = array_merge(
            glob(base_path('widgets/*/manifest.json')) ?: [],
            glob(base_path('plugins/*/manifest.json')) ?: [],
            glob(base_path('daemons/*/manifest.json')) ?: [],
        );

        foreach ($manifestGlobs as $manifestPath) {
            $manifest = json_decode((string) file_get_contents($manifestPath), true);

            if (! is_array($manifest)) {
                continue;
            }

            if (! empty($manifest['daemon'])) {
                $slug = $manifest['slug'] ?? basename(dirname($manifestPath));
                $daemons[$slug] = $this->mergeOsVariant($manifest['daemon']);
                $sources[$slug] = $this->sourceFor($manifestPath, $slug);
            }

            foreach ($manifest['daemons'] ?? [] as $config) {
                if (! is_array($config) || empty($config['name'])) {
                    continue;
                }
                $daemons[$config['name']] = $this->mergeOsVariant($config);
                $sources[$config['name']] = $this->sourceFor($manifestPath, $config['name']);
            }
        }

        $this->sourceMap = $sources;

        return $daemons;
    }

    /**
     * Overlay the "windows" block onto the daemon fields when running on Windows.
     *
     * Counterpart in Go: unit.mergeOSVariant() (daemons/drunner/unit/variant_windows.go).
     * The overlay is SHALLOW and per-field — a field is replaced whole, never merged element
     * by element, because a mixed argv is not something any manifest ever declared. Identity
     * (name/slug) is deliberately not overridable: a slug differing per OS splits one package
     * into two units, and the collision only shows up on one platform.
     */
    private function mergeOsVariant(array $config): array
    {
        $variant = $config[self::OS_VARIANT_KEY] ?? null;

        if (PHP_OS_FAMILY !== 'Windows' || ! is_array($variant)) {
            return $config;
        }

        unset($variant['name'], $variant['slug']);

        return array_replace($config, $variant);
    }

    /**
     * Direktori source satu daemon, ditentukan dari LETAK manifest — bukan dari slug,
     * sejak source daemon milik paket tinggal di dalam folder paketnya sendiri.
     *
     * Pasangannya di Go: unit.DaemonSource() (daemons/drunner/unit/token.go). Ketiga
     * cabangnya harus tetap sama: di mesin tanpa drunnerd, plist yang dirender di
     * sinilah yang menjalankan daemon.
     */
    private function sourceFor(string $manifestPath, string $slug): string
    {
        $dir = dirname($manifestPath);

        return match (dirname($dir)) {
            base_path('daemons') => $dir,
            base_path('plugins'), base_path('widgets') => $dir."/daemon/{$slug}",
            default => base_path("daemons/{$slug}"),
        };
    }

    /**
     * Direktori source untuk satu slug daemon, memicu discover() kalau petanya belum terisi.
     */
    public function sourceDir(string $slug): string
    {
        if ($this->sourceMap === null) {
            $this->discover();
        }

        return $this->sourceMap[$slug] ?? base_path("daemons/{$slug}");
    }

    /**
     * Peta token → nilai konkret untuk satu slug.
     *
     * {PORT} dan {SOCKET} datang dari blok daemon-nya sendiri, jadi config harus
     * diberikan untuk mendapatkannya. Tanpa config, keduanya tak dikenal dan
     * dibiarkan utuh — bukan diganti string kosong, yang akan menghasilkan
     * argumen seperti "127.0.0.1:" yang gagal menyala dengan galat yang tak
     * menyebut manifest sama sekali.
     *
     * Kesetaraannya dengan pembaca Go (daemons/drunner/unit/token.go) bukan
     * kerapian: di mesin tanpa drunnerd, plist yang dirender di sinilah yang
     * menjalankan daemon, dan token yang tak dikenal di sini berangkat apa
     * adanya ke argv.
     */
    public function tokens(string $slug, ?array $config = null, ?BuildTarget $sasaran = null): array
    {
        $sasaran ??= BuildTarget::host();

        $tokens = [
            '{ROOT}' => base_path(),
            '{SOURCE}' => $this->sourceDir($slug),
            '{RUNTIME}' => storage_path("daemons/{$slug}"),
            '{HOME}' => $this->home(),
            '{UID}' => (string) $this->uid(),
            // Dua token sasaran. Tanpa keduanya, satu perintah build tak bisa melayani
            // native maupun lintas-arch: cargo memindahkan keluarannya ke
            // target/{triple}/release begitu --target dipakai, dan Windows menuntut akhiran
            // .exe yang tak boleh muncul di OS lain. Pasangannya di Go: unit.Token().
            '{EXE}' => $sasaran->exe(),
            '{CARGO_OUT}' => $sasaran->cargoOut(),
        ];

        $port = $config['port'] ?? null;
        if (is_int($port) && $port >= 1 && $port <= 65535) {
            $tokens['{PORT}'] = (string) $port;
        }

        $socket = $config['socket'] ?? null;
        if (is_string($socket) && $socket !== '') {
            $tokens['{SOCKET}'] = strtr($socket, $tokens);
        }

        return $tokens;
    }

    /** Lokasi descriptor service (plist/unit file/task) untuk satu slug — lihat ServiceManager. */
    public function plistPath(string $slug): string
    {
        return $this->serviceManager->unitPath($slug);
    }

    /**
     * Rekonsiliasi service-manager OS dgn himpunan widget-berdaemon terpasang.
     *
     * @param  string|null  $only  batasi ke satu slug (dipakai lifecycle install/uninstall)
     * @param  bool  $purge  saat sweep orphan / remove: hapus juga artefak storage/daemons/{slug}
     * @param  bool  $dryRun  build + render plist, tapi JANGAN sentuh launchctl (uji aman di prod)
     * @param  bool  $force  rebuild artefak walau sudah ada (perlu setelah ubah source daemon terkompilasi)
     * @param  bool  $abaikanRunner  jalankan tanpa bertanya ke drunnerd (pelarian saat runner mati)
     * @return array<string, string> ringkasan aksi per slug
     */
    public function sync(?string $only = null, bool $purge = false, bool $dryRun = false, bool $force = false, bool $abaikanRunner = false): array
    {
        $discovered = $this->discover();
        $summary = [];
        $verb = $force ? 'rebuilt' : 'built';

        // Artefak dibangun LEBIH DULU, untuk semuanya, sebelum runner ditanya.
        // Urutannya bagian dari kontrak: runner memutuskan unit mana yang
        // dipegangnya berdasarkan manifest yang baru dibaca, dan paket yang baru
        // dipasang belum dikenalnya sampai ia diminta memuat ulang.
        $built = [];
        foreach ($discovered as $slug => $config) {
            if ($only === null || $slug === $only) {
                $built[$slug] = $this->build($slug, $config, $force);
            }
        }

        $dikelolaRunner = $abaikanRunner ? [] : $this->dikelolaRunner($dryRun);

        // Windows has drunnerd but no launchd. Artefacts are still built and the runner is
        // still reloaded; only the plist half stops here. Going on would call a launchctl that
        // does not exist, and the error would point at sync rather than at the cause.
        if (PHP_OS_FAMILY === 'Windows') {
            foreach ($discovered as $slug => $config) {
                if ($only !== null && $slug !== $only) {
                    continue;
                }

                $summary[$slug] = ($built[$slug] ? "{$verb}+" : '').(isset($dikelolaRunner[$slug])
                    ? 'runner dimuat ulang'
                    : 'menunggu drunnerd (tak ada launchd di Windows)');
            }

            return $summary;
        }

        foreach ($discovered as $slug => $config) {
            if ($only !== null && $slug !== $only) {
                continue;
            }

            // Yang dipegang runner tak ditulis plist-nya: menulisnya berarti
            // launchd punya wewenang kedua atas proses yang sama, dan pada
            // pemuatan berikutnya keduanya berebut port yang sama tanpa satu
            // pun galat muncul. Build tetap dijalankan di atas — itu satu-
            // satunya bagian sync yang masih bermakna bagi unit runner.
            if (isset($dikelolaRunner[$slug])) {
                // "dilewati" saja akan berbohong: build mungkin baru jalan dan
                // runner sudah disuruh memuat ulang, jadi daemon yang belum
                // pernah menyala MEMANG menyala oleh perintah ini. Yang
                // dilewati cuma plist-nya.
                $summary[$slug] = ($built[$slug] ? "{$verb}+" : '').'runner dimuat ulang (plist dilewati — dipegang drunner; restart manual: drunnerd restart '.$slug.')';

                continue;
            }

            $plistResult = $this->renderPlist($slug, $config, ! $dryRun);
            $changed = $built[$slug] || $plistResult['changed'] || $force;

            if ($dryRun) {
                $summary[$slug] = $changed
                    ? "{$verb}+rendered (dry-run, would restart, launchd dilewati)"
                    : 'unchanged (dry-run, tak perlu restart)';

                continue;
            }

            $this->bootstrap($slug, $changed);
            $summary[$slug] = $changed ? "{$verb}+bootstrapped (restarted)" : 'unchanged (dibiarkan jalan)';
        }

        // Orphan sweep: plist daemon yang widget-nya sudah tak ada → lepas.
        // Dilewati kalau --slug menyasar satu daemon (kecuali slug itu sendiri orphan).
        foreach ($this->installedPlistSlugs() as $slug) {
            if (isset($discovered[$slug]) || isset($dikelolaRunner[$slug])) {
                continue;
            }
            if ($only !== null && $slug !== $only) {
                continue;
            }

            if ($dryRun) {
                $summary[$slug] = 'orphan (dry-run, tak dilepas)';

                continue;
            }

            $this->remove($slug, $purge);
            $summary[$slug] = $purge ? 'orphan → dilepas + artefak dihapus' : 'orphan → dilepas';
        }

        return $summary;
    }

    /**
     * Slug yang sedang dipegang drunner, atau [] kalau runner belum terpasang.
     *
     * Runner terpasang tapi diam BUKAN alasan untuk melanjutkan: diam-diam
     * kembali menulis plist adalah persis bahaya yang gerbang ini tutup, dan
     * gejalanya (dua proses berebut satu port) tak pernah menyebut sync sebagai
     * penyebabnya. Pemanggil yang benar-benar perlu melanjutkan punya
     * --abaikan-runner.
     *
     * @return array<string, bool>
     */
    private function dikelolaRunner(bool $dryRun = false): array
    {
        if (! Runner::terpasang()) {
            return [];
        }

        try {
            // Runner disuruh membaca ulang manifest DULU. Tanpa ini, paket yang
            // baru dipasang belum ada di daftarnya, PHP menyimpulkan ia bebas,
            // lalu menulis plist untuknya — dan sejak itu runner melihat plist
            // tersebut dan menolak menjalankannya SELAMANYA. Daemon baru yang
            // tak pernah menyala, tanpa satu galat pun, karena satu urutan yang
            // terbalik.
            if (! $dryRun) {
                Runner::reload();
            }

            return Runner::dikelola();
        } catch (RuntimeException $e) {
            throw new RuntimeException(
                $e->getMessage()."\n".
                'drunnerd terpasang di mesin ini, jadi sync tak bisa tahu daemon mana yang sudah pindah tuan — '.
                'menulis plist sekarang berisiko menyalakan salinan kedua. '.
                'Nyalakan runner, atau jalankan ulang dengan --abaikan-runner kalau kamu yakin tak ada yang dipegangnya.'
            );
        }
    }

    /** Harus sama dengan PerCommandTimeout di daemons/drunner/build/build.go — dijaga DaemonBuildTimeoutParityTest. */
    public const int BUILD_TIMEOUT_SECONDS = 3600;

    /**
     * Jalankan langkah build (cwd = source daemon), skip kalau artefak "ready" sudah ada.
     *
     * @return bool apakah build benar-benar jalan (false = di-skip krn artefak "ready" sudah ada)
     */
    public function build(string $slug, ?array $config = null, bool $force = false, ?BuildTarget $sasaran = null): bool
    {
        $config ??= $this->discover()[$slug] ?? throw new RuntimeException("Daemon \"{$slug}\" tak dideklarasikan di manifest widget mana pun.");
        $sasaran ??= BuildTarget::host();
        $tokens = $this->tokens($slug, $config, $sasaran);
        $tokensBuild = $this->buildTokens($slug, $config, $sasaran);
        $source = $this->sourceDir($slug);
        $runtime = storage_path("daemons/{$slug}");
        $commands = $this->buildCommandsFor($config);

        // Unit tanpa langkah build tak butuh folder source sama sekali (mis. oneshot
        // DProject yang menjalankan `php artisan`). Menuntutnya ada membuat SATU unit
        // seperti itu menggagalkan seluruh `daemon:sync`. Pasangannya di Go:
        // build.Build() (daemons/drunner/build/build.go).
        //
        // Juga jalan untuk daemon yang "build"-nya per-OS (lihat buildCommandsFor())
        // tapi OS ini tak punya varian sama sekali — mis. daemon Rust yang belum
        // dikompilasi untuk Windows.
        if (empty($commands)) {
            return false;
        }

        if (! is_dir($source)) {
            throw new RuntimeException("Source daemon tak ditemukan: {$source}");
        }

        if (! is_dir($runtime)) {
            mkdir($runtime, 0755, true);
        }

        $ready = isset($config['ready']) ? strtr($config['ready'], $tokens) : null;
        if (! $force && $ready && file_exists($ready)) {
            return false; // sudah ter-build
        }

        foreach ($commands as $cmd) {
            // Env sasaran disuntik, bukan ditulis di manifest: Go membaca GOOS/GOARCH dan
            // cargo membaca CARGO_BUILD_TARGET sendiri, jadi perintah build yang sama
            // melayani native maupun lintas-arch tanpa satu huruf pun berubah. Yang memilih
            // SINTAKS perintah tetap host (buildCommandsFor); yang memilih SASARAN ini.
            $result = Process::path($source)
                ->env(['PATH' => $this->buildPath()] + $sasaran->env() + $this->envWheelPython($config))
                ->timeout(self::BUILD_TIMEOUT_SECONDS)
                ->run(strtr($cmd, $tokensBuild));

            if (! $result->successful()) {
                throw new RuntimeException("Build daemon \"{$slug}\" gagal pada `{$cmd}`:\n".trim($result->errorOutput() ?: $result->output()));
            }
        }

        return true;
    }

    /**
     * Token untuk perintah build: path dibuat relatif dari folder source, yang selalu jadi cwd build.
     *
     * Perintah build lewat shell, jadi path absolut berspasi memotong perintahnya. Path relatif
     * hanya berisi `..` dan nama folder tetap. Pasangannya di Go: unit.BuildToken().
     *
     * @return array<string, string>
     */
    public function buildTokens(string $slug, ?array $config = null, ?BuildTarget $sasaran = null): array
    {
        $tokens = $this->tokens($slug, $config, $sasaran);
        $source = $this->sourceDir($slug);

        foreach (['{ROOT}', '{SOURCE}', '{RUNTIME}'] as $kunci) {
            $tokens[$kunci] = self::relativePath($source, $tokens[$kunci]);
        }

        return $tokens;
    }

    /**
     * Path $ke dilihat dari folder $dari, atau $ke apa adanya kalau beda drive.
     */
    public static function relativePath(string $dari, string $ke): string
    {
        $windows = PHP_OS_FAMILY === 'Windows';
        $pecah = fn (string $p) => array_values(array_filter(explode('/', str_replace('\\', '/', $p)), fn ($s) => $s !== '' && $s !== '.'));
        $a = $pecah($dari);
        $b = $pecah($ke);
        $sama = fn (string $x, string $y) => $windows ? strcasecmp($x, $y) === 0 : $x === $y;

        $i = 0;
        while ($i < count($a) && $i < count($b) && $sama($a[$i], $b[$i])) {
            $i++;
        }

        if ($i === 0 && ($windows || ! str_starts_with($ke, '/'))) {
            return $ke;
        }

        $bagian = array_merge(array_fill(0, count($a) - $i, '..'), array_slice($b, $i));

        return $bagian === [] ? '.' : implode(DIRECTORY_SEPARATOR, $bagian);
    }

    /**
     * Arahkan pip ke wheel yang dibawa artefak, kalau ada.
     *
     * venv Python tak bisa ikut artefak — `pyvenv.cfg` dan tiap shebang `bin/` memuat path
     * absolut mesin perakit, jadi ia tak bisa dipindah dengan jujur. Yang BISA ikut adalah
     * wheel-nya, dan itu menghapus satu-satunya langkah pemasangan yang masih menuntut
     * jaringan. Yang TIDAK terhapus: python3 tetap dituntut ada di mesin pemakai.
     *
     * Lewat env, bukan lewat perintah di manifest: satu tempat, berlaku untuk daemon Python
     * mana pun, dan manifest paket tak perlu tahu artefak rilis itu ada.
     *
     * @param  array<string, mixed>  $config
     * @return array<string, string>
     */
    private function envWheelPython(array $config): array
    {
        $dir = base_path('runtime/pywheels');

        if (($config['runtime'] ?? null) !== 'python' || ! is_dir($dir)) {
            return [];
        }

        return ['PIP_NO_INDEX' => '1', 'PIP_FIND_LINKS' => $dir];
    }

    /**
     * Daftar command build untuk OS proses ini. `"build"` di manifest boleh:
     * - list string polos (berlaku sama di semua OS — bentuk lama, dipertahankan
     *   untuk command yang genuinely cross-platform, mis. daemon oneshot `php artisan`), atau
     * - object `{"darwin": [...], "linux": [...], "windows": [...]}` untuk daemon
     *   yang command build-nya beda per OS (mis. `GOOS`/`GOARCH` berbeda, atau Rust
     *   yang belum punya varian Windows sama sekali).
     *
     * @return list<string>
     */
    private function buildCommandsFor(array $config): array
    {
        $build = $config['build'] ?? [];
        if (empty($build)) {
            return [];
        }

        // List sequential (indeks 0..n) = bentuk lama, berlaku semua OS.
        if (array_is_list($build)) {
            return $build;
        }

        $key = match (PHP_OS_FAMILY) {
            'Windows' => 'windows',
            'Linux' => 'linux',
            default => 'darwin',
        };

        return $build[$key] ?? [];
    }

    /**
     * Apa yang sebenarnya akan dijalankan untuk satu slug: argv, cwd, dan env,
     * semuanya sudah tersubstitusi token.
     *
     * Dipisah dari renderPlist supaya perbandingan dengan pembaca Go memakai
     * KODE YANG SAMA dengan yang merender plist. Perbandingan yang menyalin
     * ulang empat baris substitusi ini akan hijau selamanya, termasuk saat
     * renderPlist menyimpang darinya.
     *
     * @return array{program: list<string>, cwd: string, env: array<string, string>}
     */
    public function rencana(string $slug, ?array $config = null): array
    {
        $config ??= $this->discover()[$slug] ?? throw new RuntimeException("Daemon \"{$slug}\" tak dideklarasikan.");
        $tokens = $this->tokens($slug, $config);

        $program = array_map(fn ($arg) => strtr((string) $arg, $tokens), $config['program'] ?? []);
        if (empty($program)) {
            throw new RuntimeException("Daemon \"{$slug}\": field \"program\" kosong di manifest.");
        }

        $cwd = isset($config['cwd']) ? strtr($config['cwd'], $tokens) : $this->sourceDir($slug);

        // HOME ikut, bukan hanya PATH: Caddy (yang dipakai FrankenPHP) memperingatkan
        // "unable to determine directory for user configuration" tanpanya lalu menulis
        // konfigurasinya ke cwd. Manifest yang mendeklarasikan HOME sendiri tetap menang —
        // merge di bawah yang menimpanya.
        $env = ['PATH' => $this->runtimePath(), 'HOME' => $this->home()];
        foreach (($config['env'] ?? []) as $key => $val) {
            // Key TIDAK disubstitusi — hanya value.
            $env[$key] = strtr((string) $val, $tokens);
        }

        return ['program' => $program, 'cwd' => $cwd, 'env' => $env];
    }

    /**
     * Render descriptor service (plist/unit file/task — lihat ServiceManager).
     *
     * @param  bool  $tulis  false = hitung saja, jangan sentuh berkasnya (dipakai --dry-run)
     * @return array{path: string, changed: bool} path descriptor + apakah isinya berubah
     */
    public function renderPlist(string $slug, ?array $config = null, bool $tulis = true): array
    {
        return $this->serviceManager->install($slug, $this->rencana($slug, $config), $tulis);
    }

    /**
     * Muat/segarkan daemon di service-manager OS (idempoten).
     *
     * @param  bool  $changed  restart HANYA kalau descriptor/build berubah — daemon
     *                         yang sudah jalan & tak berubah dibiarkan, supaya sync() blanket
     *                         (dipicu tiap plugin/widget install/uninstall) tak me-restart daemon
     *                         lain yang tak terkait (mis. p2pd).
     */
    public function bootstrap(string $slug, bool $changed = false): void
    {
        if (! is_file($this->plistPath($slug))) {
            $this->renderPlist($slug);
        }

        $this->serviceManager->bootstrap($slug, $changed);
    }

    /** Lepas daemon dari service-manager OS + hapus descriptor. --purge: hapus juga artefak runtime. */
    public function remove(string $slug, bool $purge = false): void
    {
        $this->serviceManager->remove($slug);

        if ($purge) {
            $this->removeDirectory(storage_path("daemons/{$slug}"));
        }
    }

    public function isLoaded(string $slug): bool
    {
        return $this->serviceManager->isLoaded($slug);
    }

    /** Slug daemon yang punya descriptor ter-generate di service-manager OS ini. */
    public function installedPlistSlugs(): array
    {
        return $this->serviceManager->installedSlugs();
    }

    // --- internal ---------------------------------------------------------

    private function uid(): int
    {
        if (PHP_OS_FAMILY === 'Windows') {
            return 0;
        }

        return function_exists('posix_getuid') ? posix_getuid() : (int) getmyuid();
    }

    /** Windows has no HOME; USERPROFILE is the only home variable there. */
    private function home(): string
    {
        return $_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: '');
    }

    /**
     * PATH untuk langkah BUILD (go/python/node/rust belum tentu ada di PATH proses induk).
     * Kandidat dipilih per-OS — macOS pakai Homebrew, Linux pakai lokasi paket distro +
     * Linuxbrew, Windows pakai lokasi installer default Go/Rust. `$PATH` yang sudah ada
     * selalu ikut sebagai fallback, jadi toolchain yang dipasang di lokasi non-standar
     * tetap kebaca selama proses induk sendiri sudah punya PATH yang benar.
     */
    private function buildPath(): string
    {
        $home = $this->home();

        if (PHP_OS_FAMILY === 'Windows') {
            $candidates = [
                $home ? $home.'\\go\\bin' : null,
                $home ? $home.'\\.cargo\\bin' : null,
                getenv('ProgramFiles').'\\Go\\bin',
                getenv('PATH') ?: '',
            ];

            return implode(';', array_filter($candidates));
        }

        $nvmCandidates = $home ? glob($home.'/.nvm/versions/node/*/bin') : [];
        $nodeBin = $nvmCandidates ? end($nvmCandidates) : null;
        $cargoBin = $home && is_dir($home.'/.cargo/bin') ? $home.'/.cargo/bin' : null;

        // Windows tak dapat satu pun prefix POSIX, dan penggabungnya WAJIB PATH_SEPARATOR:
        // huruf drive sudah memuat ':', jadi menggabung dengan ':' memecah PATH-nya.
        $osCandidates = match (PHP_OS_FAMILY) {
            'Windows' => [],
            'Linux' => ['/home/linuxbrew/.linuxbrew/bin', '/usr/local/go/bin', '/usr/bin', '/bin'],
            default => ['/opt/homebrew/bin', '/opt/homebrew/opt/php@8.5/bin', '/usr/local/go/bin'],
        };

        return implode(PATH_SEPARATOR, array_filter([
            $nodeBin,
            $cargoBin,
            ...$osCandidates,
            getenv('PATH') ?: $this->runtimePath(),
        ]));
    }

    /**
     * PATH untuk daemon saat RUNTIME (dibaca di descriptor service). Kandidat per-OS + bawaan.
     *
     * `runtime/` paling depan kalau ada: itu penanda instalasi hasil `core:bundle`, yang
     * membawa shim php/composer/npm sendiri dan sengaja tak menuntut satu pun dari sistem.
     * Kandidat Homebrew di bawahnya tak ada di mesin yang baru dipasang OS-nya.
     */
    public function runtimePath(): string
    {
        $bundel = base_path('runtime');
        $awalan = is_dir($bundel) ? $bundel.PATH_SEPARATOR : '';

        if (PHP_OS_FAMILY === 'Windows') {
            return $awalan.(getenv('PATH') ?: '');
        }

        $osCandidates = PHP_OS_FAMILY === 'Linux'
            ? '/home/linuxbrew/.linuxbrew/bin:'
            : '/opt/homebrew/bin:/opt/homebrew/opt/php@8.5/bin:';

        return $awalan.$osCandidates.'/usr/bin:/bin:/usr/sbin:/sbin';
    }

    private function removeDirectory(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }

        $items = new \RecursiveIteratorIterator(
            new \RecursiveDirectoryIterator($dir, \FilesystemIterator::SKIP_DOTS),
            \RecursiveIteratorIterator::CHILD_FIRST,
        );

        foreach ($items as $item) {
            $item->isDir() ? rmdir($item->getPathname()) : unlink($item->getPathname());
        }

        rmdir($dir);
    }
}
