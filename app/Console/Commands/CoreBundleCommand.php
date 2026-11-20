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

/** Inclusion is decided by `"protected": true` (see CoreBundle), never by pruning the working tree. */
class CoreBundleCommand extends Command
{
    protected $signature = 'core:bundle
        {--versi= : Artifact version label (default: nearest git tag, or short SHA)}
        {--out= : Artifact output directory (default: storage/app/bundles)}
        {--staging= : Working directory (default: temp directory; its contents are deleted first)}
        {--port=5758 : HTTP port written to the sidecar unit and installer}
        {--target=* : Target os-arch (e.g. linux-arm64, windows-amd64). Repeatable; default: this machine}
        {--cache= : Cross-arch runtime download cache folder (default: temp)}
        {--cache-daemon= : Rust daemon compile cache folder (default: inside --cache)}
        {--tanpa-cache-daemon : Always compile daemons from scratch}
        {--tanpa-wheel-python : Do not bundle Python daemon wheels — installing would require network}
        {--tanpa-daemon : Skip daemon compilation — the artifact will NOT be installable, only useful for inspecting the tree}
        {--tanpa-arsip : Stop at staging, do not pack into an archive}
        {--simpan-staging : Keep the staging directory when done}';

    protected $description = 'Assemble the core release artifact (dependencies + assets + daemons + engine) for this machine\'s OS';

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

        // Sequential: all targets share one download cache and one cargo registry.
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
            $this->error('Staging directory is inside the working tree: '.$staging);
            $this->line('  Assembly must not write inside base_path() — choose a --staging outside '.base_path().'.');

            return self::FAILURE;
        }

        $out = rtrim($this->option('out') ?: storage_path('app/bundles'), '/');
        $port = (int) $this->option('port');

        $this->newLine();
        $this->info("Assembling {$nama}".($sasaran->sama(BuildTarget::host()) ? '' : ' — cross-arch from '.BuildTarget::host()));

        if (is_dir($staging)) {
            if (! $this->option('no-interaction') && ! confirm("Staging {$staging} already exists — delete it?", default: true)) {
                return self::FAILURE;
            }
            File::deleteDirectory($staging);
        }
        File::ensureDirectoryExists($staging);

        $bundle = new CoreBundle($staging, fn (string $pesan) => $this->line($pesan), $sasaran);

        try {
            $this->line('<info>1/7</info> copy core tree');
            $berkas = $bundle->salinPohon();
            $this->line("  {$berkas} files");

            $this->line('<info>2/7</info> PHP dependencies');
            $bundle->pasangDependency($this->penafsirPhp(), $this->composer());

            $this->line('<info>3/7</info> frontend assets');
            $bundle->bangunAset($this->npmCli(), $this->nodeBin());

            $this->line('<info>4/7</info> daemons');
            if ($this->option('tanpa-daemon')) {
                $this->warn('  skipped (--tanpa-daemon) — this artifact will NOT be installable');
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

            $this->line('<info>6/7</info> units, installer, manifest');
            $bundle->tulisDropinSidecar($port);
            $bundle->salinDropinRepo($this->penafsirPhp());
            $bundle->tulisInstaller($port);
            // Before the manifest: its own sha256 is recorded there.
            $bundle->tulisPemeriksaKeutuhan();
            $manifest = $bundle->tulisManifest($versi);
            $bundle->tulisReadme($manifest, $port);

            $this->line('<info>7/7</info> archive');
            if ($this->option('tanpa-arsip')) {
                $this->info('Staging ready (no archive): '.$staging);

                return self::SUCCESS;
            }

            $artefak = $bundle->arsipkan($out, $nama);
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());
            $this->line('  Staging kept for inspection: '.$staging);

            return self::FAILURE;
        }

        if (! $this->option('simpan-staging')) {
            File::deleteDirectory($staging);
        }

        $this->newLine();
        $this->info('Artifact: '.$artefak.' ('.$this->ukuran($artefak).')');

        foreach ($bundle->catatan() as $catatan) {
            $this->warn('  note: '.$catatan);
        }

        return self::SUCCESS;
    }

    /** Compares normalized paths so `--staging=/tmp/../repo/x` cannot slip through. */
    private function tersentuhPohonKerja(string $staging): bool
    {
        $akar = realpath(base_path());
        $calon = $staging;

        // Staging may not exist yet: walk up to the nearest existing parent.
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

    /** Missing sources are reported by CoreBundle as README notes, not failures. */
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
     * PHP_BINARY is empty under `frankenphp php-cli` (the only interpreter in the bundler image).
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

        throw new RuntimeException('No usable PHP interpreter for assembly (PHP_BINARY is empty, `php` and `frankenphp` are not in PATH).');
    }

    /** Candidates are executed, not just stat'ed: a mounted host binary may be the wrong platform or truncated. */
    private function frankenphp(): ?string
    {
        foreach ([$this->cari('frankenphp'), base_path('frankenphp')] as $calon) {
            if ($calon && is_file($calon) && Process::run([$calon, 'version'])->successful()) {
                return $calon;
            }
        }

        return null;
    }

    /** Outside the working tree by default, like staging; CI mounts it as a volume. */
    private function cacheUnduhan(): string
    {
        return rtrim($this->option('cache') ?: sys_get_temp_dir().'/dlabsos-bundle-cache', '/');
    }

    /** Null when rustc is missing: without its version the cache key cannot be built. */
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
     * Invoked as `python -m pip`: some distros lack a bare `pip` executable.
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

    /** npm-cli.js rather than the shell wrapper: it is run as a `node` argument. */
    private function npmCli(): string
    {
        $node = $this->nodeBin();
        $cli = $node ? dirname(dirname($node)).'/lib/node_modules/npm/bin/npm-cli.js' : null;

        if ($cli === null || ! is_file($cli)) {
            throw new RuntimeException('npm-cli.js not found next to node — assembly needs npm to build assets.');
        }

        return $cli;
    }

    private function cari(string $bin): ?string
    {
        return BinaryFinder::diPath($bin);
    }

    private function ukuran(string $path): string
    {
        // filesize() may return the stale pre-archive size from the stat cache.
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
