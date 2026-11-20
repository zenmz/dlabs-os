<?php

namespace App\Support;

use App\Support\Daemon\BuildTarget;
use Closure;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Gathers the engines and toolchains an artifact carries for one target.
 * Native targets reuse the host binaries; cross-arch downloads are verified by running them or by size,
 * since a truncated download still looks plausible and only crashes on the user's machine.
 */
class TargetRuntime
{
    public const FRANKENPHP = '1.12.7';

    public const NODE = '24.15.0';

    /** PHP for Windows, where FrankenPHP has no build; version matches the one FrankenPHP bundles. */
    public const PHP_WINDOWS = '8.5.10';

    /** Octane server on Windows. */
    public const ROADRUNNER = '2025.1.15';

    public function __construct(
        private readonly BuildTarget $sasaran,
        private readonly string $cache,
        private readonly Closure $report,
    ) {}

    /**
     * @return array{frankenphp: ?string, node: ?string, npmLib: ?string, composer: ?string, phpDir: ?string, rr: ?string}
     */
    public function siapkan(array $host): array
    {
        if ($this->sasaran->sama(BuildTarget::host())) {
            return $host + ['phpDir' => null, 'rr' => null];
        }

        $this->pastikanDir($this->cache);

        return $this->sasaran->os === 'windows'
            ? $this->windows($host)
            : $this->posix($host);
    }

    private function posix(array $host): array
    {
        $arsitektur = match ("{$this->sasaran->os}-{$this->sasaran->arch}") {
            'linux-amd64' => 'linux-x86_64',
            'linux-arm64' => 'linux-aarch64',
            'darwin-arm64' => 'mac-arm64',
            'darwin-amd64' => 'mac-x86_64',
            default => throw new RuntimeException("No FrankenPHP build for {$this->sasaran}"),
        };

        $frankenphp = $this->unduh(
            'https://github.com/php/frankenphp/releases/download/v'.self::FRANKENPHP."/frankenphp-{$arsitektur}",
            'frankenphp',
        );
        chmod($frankenphp, 0755);

        ['node' => $node, 'npmLib' => $npmLib] = $this->node();

        return [
            'frankenphp' => $frankenphp,
            'node' => $node,
            'npmLib' => $npmLib,
            'composer' => $host['composer'] ?? null,
            'phpDir' => null,
            'rr' => null,
        ];
    }

    /** Windows gets the official PHP (whole folder: php.exe needs the DLLs and ext/) plus rr.exe as the Octane server. */
    private function windows(array $host): array
    {
        $php = self::PHP_WINDOWS;
        $phpZip = $this->unduh(
            "https://downloads.php.net/~windows/releases/php-{$php}-nts-Win32-vs17-x64.zip",
            "php-{$php}-win.zip",
        );
        $phpDir = $this->cache.'/php-windows';
        $this->bongkarZip($phpZip, $phpDir);

        $rr = self::ROADRUNNER;
        $rrZip = $this->unduh(
            "https://github.com/roadrunner-server/roadrunner/releases/download/v{$rr}/roadrunner-{$rr}-windows-amd64.zip",
            "roadrunner-{$rr}-win.zip",
        );
        $rrDir = $this->cache.'/roadrunner';
        $this->bongkarZip($rrZip, $rrDir);

        $rrExe = $this->cariBerkas($rrDir, 'rr.exe')
            ?? throw new RuntimeException('rr.exe not found in the RoadRunner archive.');

        ['node' => $node, 'npmLib' => $npmLib] = $this->node();

        return [
            'frankenphp' => null,
            'node' => $node,
            'npmLib' => $npmLib,
            'composer' => $host['composer'] ?? null,
            'phpDir' => $phpDir,
            'rr' => $rrExe,
        ];
    }

    /** @return array{node: ?string, npmLib: ?string} */
    private function node(): array
    {
        $v = self::NODE;

        if ($this->sasaran->os === 'windows') {
            $zip = $this->unduh("https://nodejs.org/dist/v{$v}/node-v{$v}-win-x64.zip", "node-{$v}-win.zip");
            $dir = $this->cache.'/node-win';
            $this->bongkarZip($zip, $dir);
            $akar = $this->akarTunggal($dir);

            return ['node' => $akar.'/node.exe', 'npmLib' => $akar.'/node_modules/npm'];
        }

        $arsitektur = match ("{$this->sasaran->os}-{$this->sasaran->arch}") {
            'linux-amd64' => 'linux-x64',
            'linux-arm64' => 'linux-arm64',
            'darwin-arm64' => 'darwin-arm64',
            'darwin-amd64' => 'darwin-x64',
            default => throw new RuntimeException("No Node build for {$this->sasaran}"),
        };

        $tar = $this->unduh("https://nodejs.org/dist/v{$v}/node-v{$v}-{$arsitektur}.tar.xz", "node-{$v}-{$arsitektur}.tar.xz");
        $dir = $this->cache."/node-{$arsitektur}";
        $this->pastikanDir($dir);
        $this->jalankan(['tar', '-xJf', $tar, '-C', $dir, '--strip-components=1'], 'extract node');

        return ['node' => $dir.'/bin/node', 'npmLib' => $dir.'/lib/node_modules/npm'];
    }

    /** Cached across assemblies; an existing file whose size mismatches Content-Length is re-downloaded. */
    private function unduh(string $url, string $nama): string
    {
        $tujuan = $this->cache.'/'.$nama;
        $harap = $this->ukuranJauh($url);

        if (is_file($tujuan) && ($harap === null || filesize($tujuan) === $harap)) {
            ($this->report)("    cache: {$nama}");

            return $tujuan;
        }

        ($this->report)("    download: {$nama}");
        $this->jalankan(['curl', '-fL', '--retry', '3', '--retry-all-errors', '-o', $tujuan, $url], "download {$nama}");

        clearstatcache(true, $tujuan);
        $nyata = (int) filesize($tujuan);

        if ($harap !== null && $nyata !== $harap) {
            @unlink($tujuan);
            throw new RuntimeException("Download {$nama} is incomplete: {$nyata} bytes, expected {$harap}.");
        }

        return $tujuan;
    }

    private function ukuranJauh(string $url): ?int
    {
        $hasil = Process::timeout(60)->run(['curl', '-sIL', '-o', '/dev/null', '-w', '%{size_download}\n%{header_json}', $url]);

        if (! $hasil->successful() || ! preg_match('/"content-length":\s*\[\s*"(\d+)"/i', $hasil->output(), $m)) {
            return null;
        }

        return (int) $m[1];
    }

    private function bongkarZip(string $zip, string $dir): void
    {
        if (is_dir($dir) && (glob($dir.'/*') ?: []) !== []) {
            return;
        }

        $this->pastikanDir($dir);
        $this->jalankan(['unzip', '-q', '-o', $zip, '-d', $dir], 'extract '.basename($zip));
    }

    /** Node archives wrap everything in one version-named folder. */
    private function akarTunggal(string $dir): string
    {
        $isi = array_values(array_filter(glob($dir.'/*') ?: [], 'is_dir'));

        return count($isi) === 1 ? $isi[0] : $dir;
    }

    private function cariBerkas(string $dir, string $nama): ?string
    {
        foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($dir, \FilesystemIterator::SKIP_DOTS)) as $item) {
            if ($item->getFilename() === $nama) {
                return $item->getPathname();
            }
        }

        return null;
    }

    private function pastikanDir(string $dir): void
    {
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }
    }

    private function jalankan(array $perintah, string $label): void
    {
        $hasil = Process::timeout(1800)->run($perintah);

        if (! $hasil->successful()) {
            throw new RuntimeException("{$label} failed: ".trim($hasil->errorOutput() ?: $hasil->output()));
        }
    }
}
