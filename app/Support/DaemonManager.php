<?php

namespace App\Support;

use App\Support\Daemon\BuildTarget;
use App\Support\Daemon\LaunchdServiceManager;
use App\Support\Daemon\ServiceManager;
use App\Support\Daemon\SystemdServiceManager;
use App\Support\Daemon\WindowsServiceManager;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/** Manages external daemons owned by packages; source in {package}/daemon/{slug}/, artifacts in storage/daemons/{slug}/. */
class DaemonManager
{
    private const OS_VARIANT_KEY = 'windows';

    /** @var array<string, string>|null daemon slug => source directory, filled by discover() */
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
     * Daemons declared by installed widgets/plugins/core ("daemon" single and "daemons" list, each with its own "name").
     *
     * @return array<string, array> daemon slug => raw config (tokens not substituted)
     */
    public function discover(): array
    {
        $daemons = [];
        $sources = [];

        // Core daemons (daemons/{slug}/manifest.json) have no owning package, so the orphan sweep never removes them.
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

    /** Shallow per-field overlay of the "windows" block; identity (name/slug) is never overridable. Go twin: unit.mergeOSVariant(). */
    private function mergeOsVariant(array $config): array
    {
        $variant = $config[self::OS_VARIANT_KEY] ?? null;

        if (PHP_OS_FAMILY !== 'Windows' || ! is_array($variant)) {
            return $config;
        }

        unset($variant['name'], $variant['slug']);

        return array_replace($config, $variant);
    }

    /** Source dir derived from where the manifest lives, not the slug. Go twin: unit.DaemonSource(); the three branches must match. */
    private function sourceFor(string $manifestPath, string $slug): string
    {
        $dir = dirname($manifestPath);

        return match (dirname($dir)) {
            base_path('daemons') => $dir,
            base_path('plugins'), base_path('widgets') => $dir."/daemon/{$slug}",
            default => base_path("daemons/{$slug}"),
        };
    }

    public function sourceDir(string $slug): string
    {
        if ($this->sourceMap === null) {
            $this->discover();
        }

        return $this->sourceMap[$slug] ?? base_path("daemons/{$slug}");
    }

    /** Token map for one slug; {PORT}/{SOCKET} stay untouched (not blanked) when config does not provide them. Go twin: unit.Token(). */
    public function tokens(string $slug, ?array $config = null, ?BuildTarget $sasaran = null): array
    {
        $sasaran ??= BuildTarget::host();

        $tokens = [
            '{ROOT}' => base_path(),
            '{SOURCE}' => $this->sourceDir($slug),
            '{RUNTIME}' => storage_path("daemons/{$slug}"),
            '{HOME}' => $this->home(),
            '{UID}' => (string) $this->uid(),
            // cargo moves output to target/{triple}/release under --target, and only Windows wants .exe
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

    public function plistPath(string $slug): string
    {
        return $this->serviceManager->unitPath($slug);
    }

    /**
     * Reconcile the OS service manager with the installed daemon set.
     *
     * @param  string|null  $only  limit to one slug
     * @param  bool  $purge  also delete storage/daemons/{slug} on orphan sweep
     * @param  bool  $dryRun  build and render, but never touch launchctl
     * @param  bool  $force  rebuild even when the artifact exists
     * @param  bool  $abaikanRunner  proceed without asking drunnerd (escape hatch when the runner is down)
     * @return array<string, string> action summary per slug
     */
    public function sync(?string $only = null, bool $purge = false, bool $dryRun = false, bool $force = false, bool $abaikanRunner = false): array
    {
        $discovered = $this->discover();
        $summary = [];
        $verb = $force ? 'rebuilt' : 'built';

        // Build first: a newly installed package is unknown to the runner until it reloads.
        $built = [];
        foreach ($discovered as $slug => $config) {
            if ($only === null || $slug === $only) {
                $built[$slug] = $this->build($slug, $config, $force);
            }
        }

        $dikelolaRunner = $abaikanRunner ? [] : $this->dikelolaRunner($dryRun);

        // Windows has no launchd; going on would call a launchctl that does not exist
        if (PHP_OS_FAMILY === 'Windows') {
            foreach ($discovered as $slug => $config) {
                if ($only !== null && $slug !== $only) {
                    continue;
                }

                $summary[$slug] = ($built[$slug] ? "{$verb}+" : '').(isset($dikelolaRunner[$slug])
                    ? 'runner reloaded'
                    : 'waiting for drunnerd (no launchd on Windows)');
            }

            return $summary;
        }

        foreach ($discovered as $slug => $config) {
            if ($only !== null && $slug !== $only) {
                continue;
            }

            // A plist for a runner-held unit would give launchd a second owner of the same process
            if (isset($dikelolaRunner[$slug])) {
                $summary[$slug] = ($built[$slug] ? "{$verb}+" : '').'runner reloaded (plist skipped — held by drunner; manual restart: drunnerd restart '.$slug.')';

                continue;
            }

            $plistResult = $this->renderPlist($slug, $config, ! $dryRun);
            $changed = $built[$slug] || $plistResult['changed'] || $force;

            if ($dryRun) {
                $summary[$slug] = $changed
                    ? "{$verb}+rendered (dry-run, would restart, launchd skipped)"
                    : 'unchanged (dry-run, no restart needed)';

                continue;
            }

            $this->bootstrap($slug, $changed);
            $summary[$slug] = $changed ? "{$verb}+bootstrapped (restarted)" : 'unchanged (left running)';
        }

        // Orphan sweep: plists whose package is gone
        foreach ($this->installedPlistSlugs() as $slug) {
            if (isset($discovered[$slug]) || isset($dikelolaRunner[$slug])) {
                continue;
            }
            if ($only !== null && $slug !== $only) {
                continue;
            }

            if ($dryRun) {
                $summary[$slug] = 'orphan (dry-run, not removed)';

                continue;
            }

            $this->remove($slug, $purge);
            $summary[$slug] = $purge ? 'orphan → removed + artifacts deleted' : 'orphan → removed';
        }

        return $summary;
    }

    /**
     * Slugs held by drunner, or [] when no runner is installed; an installed-but-silent runner throws instead of falling back to plists.
     *
     * @return array<string, bool>
     */
    private function dikelolaRunner(bool $dryRun = false): array
    {
        if (! Runner::terpasang()) {
            return [];
        }

        try {
            // Reload first, else a new package looks free, gets a plist, and the runner refuses it forever
            if (! $dryRun) {
                Runner::reload();
            }

            return Runner::dikelola();
        } catch (RuntimeException $e) {
            throw new RuntimeException(
                $e->getMessage()."\n".
                'drunnerd is installed on this machine, so sync cannot tell which daemons changed owner — '.
                'writing plists now risks starting a second copy. '.
                'Start the runner, or rerun with --abaikan-runner if you are sure it holds none.'
            );
        }
    }

    /** Must equal PerCommandTimeout in daemons/drunner/build/build.go. */
    public const int BUILD_TIMEOUT_SECONDS = 3600;

    /** @return bool whether a build actually ran (false = skipped, artifact already "ready") */
    public function build(string $slug, ?array $config = null, bool $force = false, ?BuildTarget $sasaran = null): bool
    {
        $config ??= $this->discover()[$slug] ?? throw new RuntimeException("Daemon \"{$slug}\" is not declared in any widget manifest.");
        $sasaran ??= BuildTarget::host();
        $tokens = $this->tokens($slug, $config, $sasaran);
        $tokensBuild = $this->buildTokens($slug, $config, $sasaran);
        $source = $this->sourceDir($slug);
        $runtime = storage_path("daemons/{$slug}");
        $commands = $this->buildCommandsFor($config);

        // No build steps (or no variant for this OS) means no source dir is needed. Go twin: build.Build()
        if (empty($commands)) {
            return false;
        }

        if (! is_dir($source)) {
            throw new RuntimeException("Daemon source not found: {$source}");
        }

        if (! is_dir($runtime)) {
            mkdir($runtime, 0755, true);
        }

        $ready = isset($config['ready']) ? strtr($config['ready'], $tokens) : null;
        if (! $force && $ready && file_exists($ready)) {
            return false;
        }

        foreach ($commands as $cmd) {
            // Target env is injected so one build command serves native and cross-arch builds
            $result = Process::path($source)
                ->env(['PATH' => $this->buildPath()] + $sasaran->env() + $this->envWheelPython($config))
                ->timeout(self::BUILD_TIMEOUT_SECONDS)
                ->run(strtr($cmd, $tokensBuild));

            if (! $result->successful()) {
                throw new RuntimeException("Daemon \"{$slug}\" build failed at `{$cmd}`:\n".trim($result->errorOutput() ?: $result->output()));
            }
        }

        return true;
    }

    /**
     * Build tokens as paths relative to the source dir (build cwd), since absolute paths with spaces break shell commands. Go twin: unit.BuildToken().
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

    /** Path $ke as seen from $dari, or $ke unchanged on a different drive. */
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
     * Point pip at bundled wheels when present (a venv itself cannot travel with the artifact).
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
     * Build commands for this OS: "build" is a plain list (all OSes) or {"darwin"|"linux"|"windows": [...]}.
     *
     * @return list<string>
     */
    private function buildCommandsFor(array $config): array
    {
        $build = $config['build'] ?? [];
        if (empty($build)) {
            return [];
        }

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
     * Resolved argv, cwd and env for a slug; shared by renderPlist and the Go-parity test so they cannot drift.
     *
     * @return array{program: list<string>, cwd: string, env: array<string, string>}
     */
    public function rencana(string $slug, ?array $config = null): array
    {
        $config ??= $this->discover()[$slug] ?? throw new RuntimeException("Daemon \"{$slug}\" is not declared.");
        $tokens = $this->tokens($slug, $config);

        $program = array_map(fn ($arg) => strtr((string) $arg, $tokens), $config['program'] ?? []);
        if (empty($program)) {
            throw new RuntimeException("Daemon \"{$slug}\": \"program\" field is empty in the manifest.");
        }

        $cwd = isset($config['cwd']) ? strtr($config['cwd'], $tokens) : $this->sourceDir($slug);

        // Without HOME, Caddy (FrankenPHP) writes its config into cwd; a manifest HOME still wins below
        $env = ['PATH' => $this->runtimePath(), 'HOME' => $this->home()];
        foreach (($config['env'] ?? []) as $key => $val) {
            $env[$key] = strtr((string) $val, $tokens);
        }

        return ['program' => $program, 'cwd' => $cwd, 'env' => $env];
    }

    /**
     * @param  bool  $tulis  false = compute only, do not touch the file (--dry-run)
     * @return array{path: string, changed: bool}
     */
    public function renderPlist(string $slug, ?array $config = null, bool $tulis = true): array
    {
        return $this->serviceManager->install($slug, $this->rencana($slug, $config), $tulis);
    }

    /** Restarts only when $changed, so a blanket sync() does not bounce unrelated daemons (e.g. p2pd). */
    public function bootstrap(string $slug, bool $changed = false): void
    {
        if (! is_file($this->plistPath($slug))) {
            $this->renderPlist($slug);
        }

        $this->serviceManager->bootstrap($slug, $changed);
    }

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

    public function installedPlistSlugs(): array
    {
        return $this->serviceManager->installedSlugs();
    }

    private function uid(): int
    {
        if (PHP_OS_FAMILY === 'Windows') {
            return 0;
        }

        return function_exists('posix_getuid') ? posix_getuid() : (int) getmyuid();
    }

    /** Windows has no HOME; USERPROFILE is its home variable. */
    private function home(): string
    {
        return $_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: '');
    }

    /** PATH for build steps: per-OS toolchain locations, with the inherited $PATH as fallback. */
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

        // Join with PATH_SEPARATOR: drive letters already contain ':'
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

    /** Daemon runtime PATH; `runtime/` (a core:bundle install with its own php/composer/npm shims) goes first. */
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
