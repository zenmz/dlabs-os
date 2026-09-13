<?php

namespace App\Support;

use App\Support\Daemon\BuildTarget;
use Closure;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Kumpulkan engine & toolchain yang akan DIBAWA artefak untuk satu sasaran.
 *
 * Sasaran native memakai binary mesin perakit — ia sudah ada, sudah terbukti jalan, dan
 * mengunduh ulang 160 MB untuk menggantinya tak menambah apa pun. Sasaran lintas-arch tak
 * punya pilihan itu: binary host salah platform, dan menaruhnya di artefak menghasilkan
 * berkas yang ADA lalu gagal saat dijalankan di mesin pemakai.
 *
 * Semua unduhan diverifikasi dengan MENJALANKAN hasilnya kalau bisa (`frankenphp version`),
 * atau dengan memeriksa ukurannya terhadap yang dijanjikan server. Unduhan yang terpotong
 * tetap bisa di-chmod dan terlihat wajar — lalu SIGSEGV jauh dari sini.
 */
class TargetRuntime
{
    public const FRANKENPHP = '1.12.7';

    public const NODE = '24.15.0';

    /** PHP untuk Windows — FrankenPHP tak punya build di sana (ADR-049). Versi disamakan dengan yang dibawa FrankenPHP. */
    public const PHP_WINDOWS = '8.5.10';

    /** Server Octane di Windows (ADR-046). */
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

    // --- per-OS -----------------------------------------------------------

    private function posix(array $host): array
    {
        $arsitektur = match ("{$this->sasaran->os}-{$this->sasaran->arch}") {
            'linux-amd64' => 'linux-x86_64',
            'linux-arm64' => 'linux-aarch64',
            'darwin-arm64' => 'mac-arm64',
            'darwin-amd64' => 'mac-x86_64',
            default => throw new RuntimeException("Tak ada build FrankenPHP untuk {$this->sasaran}"),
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

    /**
     * Windows tak dapat FrankenPHP sama sekali: yang dibawa PHP resmi Windows (folder utuh —
     * php.exe menuntut DLL dan folder ext/ di sampingnya) plus `rr.exe` sebagai server Octane.
     */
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
            ?? throw new RuntimeException('rr.exe tak ketemu di arsip RoadRunner.');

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
            default => throw new RuntimeException("Tak ada build Node untuk {$this->sasaran}"),
        };

        $tar = $this->unduh("https://nodejs.org/dist/v{$v}/node-v{$v}-{$arsitektur}.tar.xz", "node-{$v}-{$arsitektur}.tar.xz");
        $dir = $this->cache."/node-{$arsitektur}";
        $this->pastikanDir($dir);
        $this->jalankan(['tar', '-xJf', $tar, '-C', $dir, '--strip-components=1'], 'bongkar node');

        return ['node' => $dir.'/bin/node', 'npmLib' => $dir.'/lib/node_modules/npm'];
    }

    // --- unduhan ----------------------------------------------------------

    /**
     * Unduh sekali, pakai berkali-kali — cache-nya lintas-rakitan supaya tag berikutnya tak
     * menarik ulang ratusan MB. Ukuran dibandingkan dengan Content-Length: berkas yang sudah
     * ada tapi ukurannya tak cocok DIUNDUH ULANG, karena unduhan terpotong adalah kegagalan
     * yang paling mahal di sini — ia lolos sampai mesin pemakai.
     */
    private function unduh(string $url, string $nama): string
    {
        $tujuan = $this->cache.'/'.$nama;
        $harap = $this->ukuranJauh($url);

        if (is_file($tujuan) && ($harap === null || filesize($tujuan) === $harap)) {
            ($this->report)("    cache: {$nama}");

            return $tujuan;
        }

        ($this->report)("    unduh: {$nama}");
        $this->jalankan(['curl', '-fL', '--retry', '3', '--retry-all-errors', '-o', $tujuan, $url], "unduh {$nama}");

        clearstatcache(true, $tujuan);
        $nyata = (int) filesize($tujuan);

        if ($harap !== null && $nyata !== $harap) {
            @unlink($tujuan);
            throw new RuntimeException("Unduhan {$nama} tak utuh: {$nyata} byte, dijanjikan {$harap}.");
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

    // --- internal ---------------------------------------------------------

    private function bongkarZip(string $zip, string $dir): void
    {
        if (is_dir($dir) && (glob($dir.'/*') ?: []) !== []) {
            return;
        }

        $this->pastikanDir($dir);
        $this->jalankan(['unzip', '-q', '-o', $zip, '-d', $dir], 'bongkar '.basename($zip));
    }

    /** Arsip node membungkus isinya dalam satu folder bernama versi; yang dicari isinya. */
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
            throw new RuntimeException("{$label} gagal: ".trim($hasil->errorOutput() ?: $hasil->output()));
        }
    }
}
