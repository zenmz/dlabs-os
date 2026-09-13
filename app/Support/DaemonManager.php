<?php

namespace App\Support;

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
 * yang punya blok "daemon". sync() merekonsiliasi launchd dengan himpunan itu — dipicu otomatis
 * oleh widget:install/uninstall & RebuildAssetsJob, bukan command manual. Lepas dari Supervisor;
 * tiap daemon = satu plist launchd (KeepAlive) yang di-generate (tak ada path absolut hardcode).
 *
 * Token yang di-substitusi saat render: {ROOT}=base_path, {SOURCE}=source daemon
 * (lihat sourceFor()), {RUNTIME}=storage/daemons/{slug}, {HOME}, {UID}.
 */
class DaemonManager
{
    /** Name of the per-OS override block inside a manifest daemon block. */
    private const OS_VARIANT_KEY = 'windows';

    /** Prefix label launchd — sejajar dgn com.dlabs.server-test(.queue) untuk app. */
    public const LABEL_PREFIX = 'com.dlabs.server-test.daemon.';

    /** @var array<string, string>|null slug daemon => direktori source, diisi discover() */
    private ?array $sourceMap = null;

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
     * Counterpart in Go: unit.gabungVarianOS() (daemons/drunner/unit/varian_windows.go).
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
     * Pasangannya di Go: unit.SumberDaemon() (daemons/drunner/unit/token.go). Ketiga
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
    public function tokens(string $slug, ?array $config = null): array
    {
        $tokens = [
            '{ROOT}' => base_path(),
            '{SOURCE}' => $this->sourceDir($slug),
            '{RUNTIME}' => storage_path("daemons/{$slug}"),
            '{HOME}' => $this->home(),
            '{UID}' => (string) $this->uid(),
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

    public function label(string $slug): string
    {
        return self::LABEL_PREFIX.$slug;
    }

    /**
     * Plist di-generate langsung ke ~/Library/LaunchAgents/ — sama seperti plist app
     * (deploy/service.sh). Ini yang bikin daemon auto-load lagi saat login/reboot (paritas
     * dengan autostart Supervisor dulu); bootstrap dari path arbitrer hanya bertahan 1 sesi.
     */
    public function launchAgentsDir(): string
    {
        return $this->home().'/Library/LaunchAgents';
    }

    public function plistPath(string $slug): string
    {
        return $this->launchAgentsDir().'/'.$this->label($slug).'.plist';
    }

    /**
     * Rekonsiliasi launchd dgn himpunan widget-berdaemon terpasang.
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

    /** Harus sama dengan TenggatPerPerintah di daemons/drunner/bangun/bangun.go — dijaga DaemonBuildTimeoutParityTest. */
    public const int BUILD_TIMEOUT_SECONDS = 3600;

    /**
     * Jalankan langkah build (cwd = source daemon), skip kalau artefak "ready" sudah ada.
     *
     * @return bool apakah build benar-benar jalan (false = di-skip krn artefak "ready" sudah ada)
     */
    public function build(string $slug, ?array $config = null, bool $force = false): bool
    {
        $config ??= $this->discover()[$slug] ?? throw new RuntimeException("Daemon \"{$slug}\" tak dideklarasikan di manifest widget mana pun.");
        $tokens = $this->tokens($slug, $config);
        $source = $this->sourceDir($slug);
        $runtime = storage_path("daemons/{$slug}");

        // Unit tanpa langkah build tak butuh folder source sama sekali (mis. oneshot
        // DProject yang menjalankan `php artisan`). Menuntutnya ada membuat SATU unit
        // seperti itu menggagalkan seluruh `daemon:sync`. Pasangannya di Go:
        // bangun.Bangun() (daemons/drunner/bangun/bangun.go).
        if (empty($config['build'])) {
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

        foreach ($config['build'] ?? [] as $cmd) {
            $result = Process::path($source)
                ->env(['PATH' => $this->buildPath()])
                ->timeout(self::BUILD_TIMEOUT_SECONDS)
                ->run(strtr($cmd, $tokens));

            if (! $result->successful()) {
                throw new RuntimeException("Build daemon \"{$slug}\" gagal pada `{$cmd}`:\n".trim($result->errorOutput() ?: $result->output()));
            }
        }

        return true;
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

        $env = ['PATH' => $this->runtimePath()];
        foreach (($config['env'] ?? []) as $key => $val) {
            // Key TIDAK disubstitusi — hanya value.
            $env[$key] = strtr((string) $val, $tokens);
        }

        return ['program' => $program, 'cwd' => $cwd, 'env' => $env];
    }

    /**
     * Render plist launchd ke ~/Library/LaunchAgents/.
     *
     * @param  bool  $tulis  false = hitung saja, jangan sentuh berkasnya (dipakai --dry-run)
     * @return array{path: string, changed: bool} path plist + apakah isinya berubah dari sebelumnya
     */
    public function renderPlist(string $slug, ?array $config = null, bool $tulis = true): array
    {
        ['program' => $program, 'cwd' => $cwd, 'env' => $env] = $this->rencana($slug, $config);

        $label = $this->label($slug);
        $logDir = storage_path('logs');
        $xml = $this->plistXml($label, $program, $cwd, $env, [
            'out' => "{$logDir}/launchd-daemon-{$slug}.log",
            'err' => "{$logDir}/launchd-daemon-{$slug}-error.log",
        ]);

        $path = $this->plistPath($slug);
        $existing = is_file($path) ? file_get_contents($path) : null;
        $changed = $existing !== $xml;

        // --dry-run dijanjikan "aman di produksi", jadi ia tak boleh meninggalkan
        // berkas apa pun. Plist yang tertinggal untuk daemon yang sudah pindah ke
        // drunner adalah salinan kedua yang menunggu bootstrap atau login
        // berikutnya untuk menyala — dan tak ada yang akan mengaitkannya dengan
        // sebuah dry-run berhari-hari sebelumnya.
        if (! $tulis) {
            return ['path' => $path, 'changed' => $changed];
        }

        $dir = $this->launchAgentsDir();
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }
        if ($changed) {
            file_put_contents($path, $xml);
        }

        return ['path' => $path, 'changed' => $changed];
    }

    /**
     * Muat/segarkan daemon di launchd (idempoten).
     *
     * @param  bool  $changed  restart (`kickstart -k`) HANYA kalau plist/build berubah — daemon
     *                         yang sudah jalan & tak berubah dibiarkan, supaya sync() blanket
     *                         (dipicu tiap plugin/widget install/uninstall) tak me-restart daemon
     *                         lain yang tak terkait (mis. p2pd).
     */
    public function bootstrap(string $slug, bool $changed = false): void
    {
        $plist = $this->plistPath($slug);
        if (! is_file($plist)) {
            $this->renderPlist($slug);
        }

        if ($this->isLoaded($slug)) {
            if ($changed) {
                $this->launchctl(['kickstart', '-k', $this->domainTarget($slug)]);
            }

            return;
        }

        $this->launchctl(['bootstrap', $this->guiDomain(), $plist]);
    }

    /** Lepas daemon dari launchd + hapus plist. --purge: hapus juga artefak runtime. */
    public function remove(string $slug, bool $purge = false): void
    {
        $this->launchctl(['bootout', $this->domainTarget($slug)], allowFail: true);

        $plist = $this->plistPath($slug);
        if (is_file($plist)) {
            unlink($plist);
        }

        if ($purge) {
            $this->removeDirectory(storage_path("daemons/{$slug}"));
        }
    }

    public function isLoaded(string $slug): bool
    {
        return $this->launchctl(['print', $this->domainTarget($slug)], allowFail: true)->successful();
    }

    /** Slug daemon yang punya plist ter-generate di ~/Library/LaunchAgents/. */
    public function installedPlistSlugs(): array
    {
        $slugs = [];
        foreach (glob($this->launchAgentsDir().'/'.self::LABEL_PREFIX.'*.plist') ?: [] as $file) {
            $label = basename($file, '.plist');
            $slugs[] = substr($label, strlen(self::LABEL_PREFIX));
        }

        return $slugs;
    }

    // --- internal ---------------------------------------------------------

    private function launchctl(array $args, bool $allowFail = false)
    {
        $result = Process::run(array_merge(['launchctl'], $args));

        if (! $allowFail && ! $result->successful()) {
            throw new RuntimeException('launchctl '.implode(' ', $args).' gagal: '.trim($result->errorOutput() ?: $result->output()));
        }

        return $result;
    }

    private function guiDomain(): string
    {
        return 'gui/'.$this->uid();
    }

    private function domainTarget(string $slug): string
    {
        return $this->guiDomain().'/'.$this->label($slug);
    }

    /** Windows has no POSIX uid; unit.uidToken() in Go answers 0 there too, so both readers agree. */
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
     * PATH untuk langkah BUILD (go/python/node/rust tak ada di PATH launchd/Octane).
     * Pola sama dgn RebuildAssetsJob::buildPath() — node/nvm + homebrew + php@8.5 + bawaan.
     * ~/.cargo/bin ditambah untuk daemon Rust (mis. p2pd/iroh) yang di-build via `cargo`.
     */
    private function buildPath(): string
    {
        $home = $this->home();
        $candidates = $home ? glob($home.'/.nvm/versions/node/*/bin') : [];
        $nodeBin = $candidates ? end($candidates) : null;
        $cargoBin = $home && is_dir($home.'/.cargo/bin') ? $home.'/.cargo/bin' : null;

        // Joining with ':' is fatal on Windows, where a drive letter already contains one.
        $prefixes = PHP_OS_FAMILY === 'Windows' ? [] : [
            '/opt/homebrew/bin',
            '/opt/homebrew/opt/php@8.5/bin',
            '/usr/local/go/bin',
        ];

        return implode(PATH_SEPARATOR, array_filter([
            $nodeBin,
            $cargoBin,
            ...$prefixes,
            getenv('PATH') ?: $this->runtimePath(),
        ]));
    }

    /** PATH untuk daemon saat RUNTIME (dibaca di plist). Cukup homebrew + bawaan. */
    private function runtimePath(): string
    {
        // Windows has no plist to pin a PATH into, so the daemon inherits the caller's.
        if (PHP_OS_FAMILY === 'Windows') {
            return getenv('PATH') ?: 'C:\Windows\system32';
        }

        return '/opt/homebrew/bin:/opt/homebrew/opt/php@8.5/bin:/usr/bin:/bin:/usr/sbin:/sbin';
    }

    private function plistXml(string $label, array $program, string $cwd, array $env, array $logs): string
    {
        $args = implode("\n", array_map(
            fn ($a) => '        <string>'.htmlspecialchars($a, ENT_XML1).'</string>',
            $program,
        ));

        $envEntries = '';
        foreach ($env as $key => $val) {
            $envEntries .= '        <key>'.htmlspecialchars($key, ENT_XML1).'</key>'."\n";
            $envEntries .= '        <string>'.htmlspecialchars($val, ENT_XML1).'</string>'."\n";
        }

        $e = fn (string $s) => htmlspecialchars($s, ENT_XML1);

        return <<<XML
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
          "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
        <plist version="1.0">
        <dict>
            <key>Label</key>
            <string>{$e($label)}</string>

            <key>ProgramArguments</key>
            <array>
        {$args}
            </array>

            <key>WorkingDirectory</key>
            <string>{$e($cwd)}</string>

            <key>EnvironmentVariables</key>
            <dict>
        {$envEntries}    </dict>

            <key>RunAtLoad</key>
            <true/>

            <key>KeepAlive</key>
            <dict>
                <key>Crashed</key>
                <true/>
                <key>SuccessfulExit</key>
                <false/>
            </dict>

            <key>ThrottleInterval</key>
            <integer>5</integer>

            <key>StandardOutPath</key>
            <string>{$e($logs['out'])}</string>

            <key>StandardErrorPath</key>
            <string>{$e($logs['err'])}</string>
        </dict>
        </plist>
        XML;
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
