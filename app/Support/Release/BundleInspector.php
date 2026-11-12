<?php

namespace App\Support\Release;

use RuntimeException;
use ZipArchive;

class BundleInspector
{
    public function __construct(
        private ?ScriptSyntaxValidator $validator = null,
    ) {
        $this->validator = $validator ?? new ScriptSyntaxValidator();
    }

    /**
     * Memeriksa kelengkapan, keutuhan struktural, magic bytes, dan sintaks skrip artefak rilis core.
     */
    public function inspect(string $artifactPath): BundleInspectionReport
    {
        if (! is_file($artifactPath)) {
            throw new RuntimeException("Berkas artefak tidak ditemukan: {$artifactPath}");
        }

        $base = basename($artifactPath);
        $sizeBytes = (int) filesize($artifactPath);

        [$os, $arch] = $this->detectTarget($base);
        $report = new BundleInspectionReport($artifactPath, $os, $arch, $sizeBytes);

        $isZip = str_ends_with($base, '.zip');
        $entries = $isZip ? $this->scanZipEntries($artifactPath) : $this->scanTarEntries($artifactPath);

        $report->setDetail('total_entries', count($entries));
        $folderPrefix = $this->extractFolderPrefix($base);

        // 1. Verifikasi berkas wajib per-OS
        $this->verifyMandatoryFiles($report, $entries, $os, $folderPrefix);

        // 2. Verifikasi magic bytes binary engine
        $this->verifyMagicBytes($report, $artifactPath, $isZip, $os, $folderPrefix);

        // 3. Verifikasi sintaks skrip pemasangan
        $this->verifyInstallerScripts($report, $artifactPath, $isZip, $os, $folderPrefix);

        // 4. Verifikasi absennya berkas terlarang
        $this->verifyForbiddenFiles($report, $entries);

        // 5. Verifikasi MANIFEST.json
        $this->verifyManifest($report, $artifactPath, $isZip, $os, $arch, $folderPrefix);

        return $report;
    }

    private function detectTarget(string $filename): array
    {
        $os = 'linux';
        if (str_contains($filename, '-windows-')) {
            $os = 'windows';
        } elseif (str_contains($filename, '-darwin-')) {
            $os = 'darwin';
        }

        $arch = str_contains($filename, '-arm64') ? 'arm64' : 'amd64';

        return [$os, $arch];
    }

    private function extractFolderPrefix(string $filename): string
    {
        $name = preg_replace('/\.tar\.(gz|bz2)$/', '', $filename);

        return preg_replace('/\.zip$/', '', $name);
    }

    private function scanZipEntries(string $path): array
    {
        $zip = new ZipArchive();
        if ($zip->open($path) !== true) {
            throw new RuntimeException("Gagal membuka zip arsip: {$path}");
        }

        $entries = [];
        for ($i = 0; $i < $zip->numFiles; $i++) {
            $name = $zip->getNameIndex($i);
            if ($name !== false) {
                $entries[] = $name;
            }
        }
        $zip->close();

        return $entries;
    }

    private function scanTarEntries(string $path): array
    {
        $gz = gzopen($path, 'rb');
        if ($gz === false) {
            throw new RuntimeException("Gagal membuka tar.gz arsip: {$path}");
        }

        $entries = [];
        $namaPanjang = null;

        while (($header = gzread($gz, 512)) !== false && strlen($header) === 512) {
            if (trim($header, "\0") === '') {
                break;
            }

            $nama = $namaPanjang ?? rtrim(substr($header, 0, 100), "\0");
            $namaPanjang = null;
            $ukuran = (int) octdec(trim(substr($header, 124, 12), "\0 ") ?: '0');
            $blok = (int) ceil($ukuran / 512) * 512;
            $tipe = $header[156];

            if ($tipe === 'L') {
                $namaPanjang = rtrim($this->readTarExact($gz, $ukuran, $blok), "\0");
                continue;
            }

            $entries[] = $nama;
            if ($blok > 0) {
                gzseek($gz, gztell($gz) + $blok);
            }
        }

        gzclose($gz);

        return $entries;
    }

    private function readTarExact($gz, int $ukuran, int $blok): string
    {
        $data = '';
        while (strlen($data) < $blok) {
            $chunk = gzread($gz, min(8192, $blok - strlen($data)));
            if ($chunk === false || $chunk === '') {
                break;
            }
            $data .= $chunk;
        }

        return substr($data, 0, $ukuran);
    }

    private function readFileFromArchive(string $archivePath, bool $isZip, string $entryName): ?string
    {
        if ($isZip) {
            $zip = new ZipArchive();
            if ($zip->open($archivePath) !== true) {
                return null;
            }

            $content = $zip->getFromName($entryName);
            if ($content === false) {
                for ($i = 0; $i < $zip->numFiles; $i++) {
                    $name = $zip->getNameIndex($i);
                    if ($name !== false && ($name === $entryName || str_ends_with($name, '/'.$entryName))) {
                        $content = $zip->getFromIndex($i);
                        break;
                    }
                }
            }
            $zip->close();

            return $content !== false ? $content : null;
        }

        $gz = gzopen($archivePath, 'rb');
        if ($gz === false) {
            return null;
        }

        $namaPanjang = null;
        $content = null;

        while (($header = gzread($gz, 512)) !== false && strlen($header) === 512) {
            if (trim($header, "\0") === '') {
                break;
            }

            $nama = $namaPanjang ?? rtrim(substr($header, 0, 100), "\0");
            $namaPanjang = null;
            $ukuran = (int) octdec(trim(substr($header, 124, 12), "\0 ") ?: '0');
            $blok = (int) ceil($ukuran / 512) * 512;
            $tipe = $header[156];

            if ($tipe === 'L') {
                $namaPanjang = rtrim($this->readTarExact($gz, $ukuran, $blok), "\0");
                continue;
            }

            if ($nama === $entryName || str_ends_with($nama, '/'.$entryName)) {
                $content = $this->readTarExact($gz, $ukuran, $blok);
                break;
            }

            if ($blok > 0) {
                gzseek($gz, gztell($gz) + $blok);
            }
        }

        gzclose($gz);

        return $content;
    }

    private function hasEntry(array $entries, string $suffix): bool
    {
        foreach ($entries as $e) {
            if (str_ends_with($e, '/'.$suffix) || $e === $suffix || str_ends_with($e, $suffix)) {
                return true;
            }
        }

        return false;
    }

    private function verifyMandatoryFiles(BundleInspectionReport $report, array $entries, string $os, string $prefix): void
    {
        $mandatory = ($os === 'windows')
            ? [
                'runtime/php.exe',
                'runtime/node.exe',
                'runtime/npm.cmd',
                'runtime/php.cmd',
                'runtime/composer.phar',
                'rr.exe',
                'install.ps1',
                'storage/daemons/p2p/p2pd.exe',
                'storage/daemons/drunner/drunnerd.exe',
            ]
            : [
                'frankenphp',
                'runtime/node',
                'runtime/npm',
                'runtime/php',
                'runtime/composer',
                'runtime/composer.phar',
                'install.sh',
                'storage/daemons/p2p/p2pd',
                'storage/daemons/drunner/drunnerd',
            ];

        $common = [
            'public/build/manifest.json',
            'storage/daemons/drunner/units.d/app-http.json',
            'MANIFEST.json',
        ];

        foreach (array_merge($mandatory, $common) as $file) {
            if ($this->hasEntry($entries, $file)) {
                $report->addPass("Berkas wajib ada: {$file}");
            } else {
                $report->addFailure('mandatory_missing', "Berkas wajib hilang dari artefak: {$file}");
            }
        }

        // Cek direktori dependensi utama
        if ($this->hasEntry($entries, 'vendor/autoload.php')) {
            $report->addPass('Direktori vendor/autoload.php terverifikasi');
        } else {
            $report->addFailure('vendor_missing', 'Direktori vendor/ hilang dari artefak');
        }

        $hasNodeModules = false;
        foreach ($entries as $e) {
            if (str_contains($e, '/node_modules/')) {
                $hasNodeModules = true;
                break;
            }
        }
        if ($hasNodeModules) {
            $report->addPass('Direktori node_modules/ terverifikasi');
        } else {
            $report->addFailure('node_modules_missing', 'Direktori node_modules/ hilang dari artefak');
        }
    }

    private function verifyMagicBytes(BundleInspectionReport $report, string $archivePath, bool $isZip, string $os, string $prefix): void
    {
        $binaryToCheck = match ($os) {
            'windows' => 'rr.exe',
            default => 'frankenphp',
        };

        $content = $this->readFileFromArchive($archivePath, $isZip, "{$prefix}/{$binaryToCheck}")
            ?? $this->readFileFromArchive($archivePath, $isZip, $binaryToCheck);
        if ($content === null || strlen($content) < 4) {
            $report->addFailure('magic_read_failed', "Tidak dapat membaca binary engine '{$binaryToCheck}' untuk verifikasi magic bytes");
            return;
        }

        $magicHex = bin2hex(substr($content, 0, 4));

        switch ($os) {
            case 'windows':
                // Format PE Windows dimulai dengan 'MZ' (\x4D\x5A => 4d5a)
                if (str_starts_with($magicHex, '4d5a')) {
                    $report->addPass("Magic bytes engine {$binaryToCheck} sah sebagai PE executable Windows (4d5a)");
                } else {
                    $report->addFailure('magic_invalid', "Engine {$binaryToCheck} bukan PE Windows (magic: {$magicHex})");
                }
                break;
            case 'linux':
                // Format ELF Linux dimulai dengan \x7FELF (7f454c46)
                if ($magicHex === '7f454c46') {
                    $report->addPass("Magic bytes engine {$binaryToCheck} sah sebagai ELF Linux (7f454c46)");
                } else {
                    $report->addFailure('magic_invalid', "Engine {$binaryToCheck} bukan ELF Linux (magic: {$magicHex})");
                }
                break;
            case 'darwin':
                // Format Mach-O macOS (cffaedfe, cefaedfe, cafebabe)
                if (in_array($magicHex, ['cffaedfe', 'cefaedfe', 'cafebabe', 'feedface', 'feedfacf'], true)) {
                    $report->addPass("Magic bytes engine {$binaryToCheck} sah sebagai Mach-O macOS ({$magicHex})");
                } else {
                    $report->addFailure('magic_invalid', "Engine {$binaryToCheck} bukan Mach-O macOS (magic: {$magicHex})");
                }
                break;
        }
    }

    private function verifyInstallerScripts(BundleInspectionReport $report, string $archivePath, bool $isZip, string $os, string $prefix): void
    {
        if ($os === 'windows') {
            $psContent = $this->readFileFromArchive($archivePath, $isZip, "{$prefix}/install.ps1")
                ?? $this->readFileFromArchive($archivePath, $isZip, 'install.ps1');
            if ($psContent !== null) {
                $errs = $this->validator->validatePowerShell($psContent);
                if (empty($errs)) {
                    $report->addPass('Sintaks PowerShell install.ps1 valid');
                } else {
                    foreach ($errs as $err) {
                        $report->addFailure('ps1_syntax_error', "install.ps1: {$err}");
                    }
                }
            }

            $cmdContent = $this->readFileFromArchive($archivePath, $isZip, "{$prefix}/runtime/php.cmd")
                ?? $this->readFileFromArchive($archivePath, $isZip, 'runtime/php.cmd');
            if ($cmdContent !== null) {
                $cmdErrs = $this->validator->validateCmdShim($cmdContent);
                if (empty($cmdErrs)) {
                    $report->addPass('Pola %~dp0 pada runtime/php.cmd valid');
                } else {
                    foreach ($cmdErrs as $err) {
                        $report->addFailure('cmd_shim_error', "php.cmd: {$err}");
                    }
                }
            }
        } else {
            $shContent = $this->readFileFromArchive($archivePath, $isZip, "{$prefix}/install.sh")
                ?? $this->readFileFromArchive($archivePath, $isZip, 'install.sh');
            if ($shContent !== null) {
                $errs = $this->validator->validatePosixShell($shContent);
                if (empty($errs)) {
                    $report->addPass('Sintaks POSIX shell install.sh valid');
                } else {
                    foreach ($errs as $err) {
                        $report->addFailure('sh_syntax_error', "install.sh: {$err}");
                    }
                }
            }
        }
    }

    private function verifyForbiddenFiles(BundleInspectionReport $report, array $entries): void
    {
        $hasTarget = false;
        $hasVenv = false;
        $hasCompiledCache = false;
        $hasRepoTests = false;
        $unauthorizedPackages = [];

        foreach ($entries as $e) {
            if (str_contains($e, '/target/')) {
                $hasTarget = true;
            }
            if (str_contains($e, '/.venv/')) {
                $hasVenv = true;
            }
            if (preg_match('#/bootstrap/cache/.+\.php$#', $e) && ! str_ends_with($e, '.gitignore')) {
                $hasCompiledCache = true;
            }

            // Larangan tests/ milik repo (di luar vendor/ dan node_modules/)
            if (! str_contains($e, '/vendor/') && ! str_contains($e, '/node_modules/')) {
                if (preg_match('#/(tests|Tests)/#', $e)) {
                    $hasRepoTests = true;
                }

                // Cek paket non-protected
                if (preg_match('#/(plugins|widgets)/([^/]+)/#', $e, $m)) {
                    $pkg = $m[2];
                    if (! in_array($pkg, ['DChat', 'DMarket', 'DSystem', 'AiChat', 'Greeting', 'Metrics'], true)) {
                        $unauthorizedPackages[$pkg] = true;
                    }
                }
            }
        }

        if (! $hasTarget) {
            $report->addPass('Bebas dari sisa build target/');
        } else {
            $report->addFailure('forbidden_target', 'Artefak memuat direktori sisa build target/');
        }

        if (! $hasVenv) {
            $report->addPass('Bebas dari direktori virtualenv .venv/');
        } else {
            $report->addFailure('forbidden_venv', 'Artefak memuat direktori .venv/');
        }

        if (! $hasCompiledCache) {
            $report->addPass('Bebas dari cache kompilasi bootstrap/cache/*.php');
        } else {
            $report->addFailure('forbidden_cache', 'Artefak memuat sisa manifest bootstrap/cache/');
        }

        if (! $hasRepoTests) {
            $report->addPass('Bebas dari direktori tests/ milik repo');
        } else {
            $report->addFailure('forbidden_tests', 'Artefak memuat direktori tests/ milik repo');
        }

        if (empty($unauthorizedPackages)) {
            $report->addPass('Hanya memuat paket protected bawaan kernel');
        } else {
            $pkgs = implode(', ', array_keys($unauthorizedPackages));
            $report->addFailure('unauthorized_packages', "Paket non-bawaan menyelinap ke artefak: {$pkgs}");
        }
    }

    private function verifyManifest(BundleInspectionReport $report, string $archivePath, bool $isZip, string $os, string $arch, string $prefix): void
    {
        $raw = $this->readFileFromArchive($archivePath, $isZip, "{$prefix}/MANIFEST.json")
            ?? $this->readFileFromArchive($archivePath, $isZip, 'MANIFEST.json');
        if ($raw === null) {
            $report->addFailure('manifest_read', 'Gagal membaca berkas MANIFEST.json');
            return;
        }

        $data = json_decode($raw, true);
        if (! is_array($data)) {
            $report->addFailure('manifest_corrupt', 'MANIFEST.json bukan format JSON valid');
            return;
        }

        $report->setDetail('manifest_version', $data['versi'] ?? 'unknown');
        $report->setDetail('manifest_commit', $data['commit'] ?? 'unknown');

        if (($data['os'] ?? '') === $os && ($data['arch'] ?? '') === $arch) {
            $report->addPass("MANIFEST.json cocok dengan target ({$os}/{$arch})");
        } else {
            $report->addFailure('manifest_mismatch', "Target di MANIFEST.json ({$data['os']}/{$data['arch']}) tidak cocok dengan nama artefak ({$os}/{$arch})");
        }
    }
}
