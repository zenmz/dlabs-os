<?php

namespace Tests\Feature\Packaging;

use App\Support\Release\BundleInspector;
use Phar;
use PharData;
use Tests\TestCase;
use ZipArchive;

class BundleInspectionTest extends TestCase
{
    private string $tempDir;

    private string $validZip;

    private string $corruptZip;

    private string $validTarGz;

    protected function setUp(): void
    {
        parent::setUp();

        $this->tempDir = sys_get_temp_dir().'/bundle_inspect_test_'.uniqid();
        mkdir($this->tempDir, 0755, true);

        $this->validZip = $this->createMockWindowsZip($this->tempDir.'/dlabs-core-v1.0.0-windows-amd64.zip');
        $this->corruptZip = $this->createCorruptWindowsZip($this->tempDir.'/dlabs-core-corrupt-windows-amd64.zip');
        $this->validTarGz = $this->createMockLinuxTarGz($this->tempDir.'/dlabs-core-v1.0.0-linux-amd64.tar.gz');
    }

    protected function tearDown(): void
    {
        @unlink($this->validZip);
        @unlink($this->corruptZip);
        @unlink($this->validTarGz);
        @rmdir($this->tempDir);

        parent::tearDown();
    }

    public function test_bundle_inspector_memvalidasi_bundle_windows_valid(): void
    {
        $inspector = new BundleInspector;
        $report = $inspector->inspect($this->validZip);

        $this->assertTrue($report->isPassed(), 'Bundle valid seharusnya lolos verifikasi: '.json_encode($report->failures));
        $this->assertSame('windows', $report->targetOs);
        $this->assertSame('amd64', $report->targetArch);
        $this->assertEmpty($report->failures);
        $this->assertNotEmpty($report->passedChecks);
    }

    public function test_bundle_inspector_memvalidasi_bundle_linux_targz_valid(): void
    {
        $inspector = new BundleInspector;
        $report = $inspector->inspect($this->validTarGz);

        $this->assertTrue($report->isPassed(), 'Bundle Linux tar.gz seharusnya lolos: '.json_encode($report->failures));
        $this->assertSame('linux', $report->targetOs);
        $this->assertSame('amd64', $report->targetArch);
        $this->assertEmpty($report->failures);

        // Pastikan magic bytes ELF dan skrip install.sh tercatat
        $passes = collect($report->passedChecks);
        $this->assertTrue($passes->contains(fn ($p) => str_contains($p, 'Linux ELF')));
        $this->assertTrue($passes->contains(fn ($p) => str_contains($p, 'install.sh POSIX shell syntax valid')));
    }

    public function test_bundle_inspector_mendeteksi_kegagalan_kritis(): void
    {
        $inspector = new BundleInspector;
        $report = $inspector->inspect($this->corruptZip);

        $this->assertFalse($report->isPassed());
        $failureKeys = collect($report->failures)->pluck('check')->all();

        // Harus mendeteksi magic bytes tidak valid pada binary engine
        $this->assertContains('magic_invalid', $failureKeys);

        // Harus mendeteksi berkas terlarang target/ dan .venv/
        $this->assertContains('forbidden_target', $failureKeys);
        $this->assertContains('forbidden_venv', $failureKeys);

        // Harus mendeteksi sintaks powershell rusak
        $this->assertContains('ps1_syntax_error', $failureKeys);
    }

    public function test_artisan_core_bundle_inspect_command_sukses_dan_gagal(): void
    {
        // Uji command pada zip Windows valid
        $this->artisan('core:bundle-inspect', ['artefak' => $this->validZip])
            ->expectsOutputToContain('STATUS: PASSED')
            ->assertSuccessful();

        // Uji command pada tar.gz Linux valid
        $this->artisan('core:bundle-inspect', ['artefak' => $this->validTarGz])
            ->expectsOutputToContain('STATUS: PASSED')
            ->assertSuccessful();

        // Uji command format JSON
        $this->artisan('core:bundle-inspect', ['artefak' => $this->validZip, '--json' => true])
            ->assertSuccessful();

        // Uji command pada berkas korup
        $this->artisan('core:bundle-inspect', ['artefak' => $this->corruptZip])
            ->expectsOutputToContain('STATUS: FAILED')
            ->assertFailed();
    }

    private function createMockWindowsZip(string $outputPath): string
    {
        $zip = new ZipArchive;
        $zip->open($outputPath, ZipArchive::CREATE | ZipArchive::OVERWRITE);

        $prefix = 'dlabs-core-v1.0.0-windows-amd64';
        $peHeader = "MZ\x90\x00\x03\x00\x00\x00\x04\x00\x00\x00";

        // Magic PE binaries
        $zip->addFromString("{$prefix}/runtime/php.exe", $peHeader);
        $zip->addFromString("{$prefix}/runtime/node.exe", $peHeader);
        $zip->addFromString("{$prefix}/rr.exe", $peHeader);
        $zip->addFromString("{$prefix}/storage/daemons/p2p/p2pd.exe", $peHeader);
        $zip->addFromString("{$prefix}/storage/daemons/drunner/drunnerd.exe", $peHeader);

        // Batch shims
        $zip->addFromString("{$prefix}/runtime/npm.cmd", '@"%~dp0node.exe" "%~dp0npm" %*');
        $zip->addFromString("{$prefix}/runtime/php.cmd", '@"%~dp0php.exe" %*');
        $zip->addFromString("{$prefix}/runtime/composer.phar", '<?php // Composer binary stub');

        // Valid PowerShell installer
        $validPs = <<<'PS1'
$ErrorActionPreference = "Stop"
$appDir = $PSScriptRoot

& "$appDir\runtime\php.exe" "$appDir\artisan" env:init --force
& "$appDir\runtime\php.exe" "$appDir\artisan" migrate --force
& "$appDir\runtime\php.exe" "$appDir\artisan" runner:install
PS1;
        $zip->addFromString("{$prefix}/install.ps1", $validPs);

        // Config & manifest files
        $zip->addFromString("{$prefix}/public/build/manifest.json", '{"resources/js/app.js": {"file": "assets/app.js"}}');
        $zip->addFromString("{$prefix}/storage/daemons/drunner/units.d/app-http.json", '{"name": "app-http"}');
        $zip->addFromString("{$prefix}/vendor/autoload.php", '<?php // Vendor autoload');
        $zip->addFromString("{$prefix}/node_modules/@dlabs/core/index.js", 'module.exports = {};');

        // MANIFEST.json
        $manifest = json_encode([
            'versi' => '1.0.0',
            'commit' => 'abcdef123456',
            'os' => 'windows',
            'arch' => 'amd64',
        ], JSON_PRETTY_PRINT);
        $zip->addFromString("{$prefix}/MANIFEST.json", $manifest);

        $zip->close();

        return $outputPath;
    }

    private function createMockLinuxTarGz(string $outputPath): string
    {
        $tarPath = str_replace('.tar.gz', '.tar', $outputPath);
        if (file_exists($tarPath)) {
            @unlink($tarPath);
        }
        if (file_exists($outputPath)) {
            @unlink($outputPath);
        }

        $phar = new PharData($tarPath);
        $prefix = 'dlabs-core-v1.0.0-linux-amd64';
        $elfHeader = "\x7FELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00";

        // ELF binaries
        $phar->addFromString("{$prefix}/frankenphp", $elfHeader);
        $phar->addFromString("{$prefix}/runtime/node", $elfHeader);
        $phar->addFromString("{$prefix}/runtime/npm", "#!/bin/sh\nexec node npm \"$@\"\n");
        $phar->addFromString("{$prefix}/runtime/php", $elfHeader);
        $phar->addFromString("{$prefix}/runtime/composer", "#!/bin/sh\nexec php composer.phar \"$@\"\n");
        $phar->addFromString("{$prefix}/runtime/composer.phar", '<?php // Composer binary stub');
        $phar->addFromString("{$prefix}/storage/daemons/p2p/p2pd", $elfHeader);
        $phar->addFromString("{$prefix}/storage/daemons/drunner/drunnerd", $elfHeader);

        // POSIX install.sh
        $shScript = <<<'BASH'
#!/bin/sh
set -eu

echo "Installing DLabs Core on Linux..."
BASH;
        $phar->addFromString("{$prefix}/install.sh", $shScript);

        // Config & manifest files
        $phar->addFromString("{$prefix}/public/build/manifest.json", '{"resources/js/app.js": {"file": "assets/app.js"}}');
        $phar->addFromString("{$prefix}/storage/daemons/drunner/units.d/app-http.json", '{"name": "app-http"}');
        $phar->addFromString("{$prefix}/vendor/autoload.php", '<?php // Vendor autoload');
        $phar->addFromString("{$prefix}/node_modules/@dlabs/core/index.js", 'module.exports = {};');

        // MANIFEST.json
        $manifest = json_encode([
            'versi' => '1.0.0',
            'commit' => 'abcdef123456',
            'os' => 'linux',
            'arch' => 'amd64',
        ], JSON_PRETTY_PRINT);
        $phar->addFromString("{$prefix}/MANIFEST.json", $manifest);

        $phar->compress(Phar::GZ);
        unset($phar);
        @unlink($tarPath);

        return $outputPath;
    }

    private function createCorruptWindowsZip(string $outputPath): string
    {
        $zip = new ZipArchive;
        $zip->open($outputPath, ZipArchive::CREATE | ZipArchive::OVERWRITE);

        $prefix = 'dlabs-core-corrupt-windows-amd64';

        // rr.exe korup (bukan magic MZ 4d5a)
        $zip->addFromString("{$prefix}/rr.exe", 'BAD_MAGIC_HEADER');

        // Skrip PowerShell tidak lengkap dan kurung kurawal ganjil
        $zip->addFromString("{$prefix}/install.ps1", '$ErrorActionPreference = "Stop" { missing close brace');

        // Berkas terlarang
        $zip->addFromString("{$prefix}/target/release/drunnerd.exe", 'forbidden target artifact');
        $zip->addFromString("{$prefix}/.venv/bin/python", 'forbidden venv binary');
        $zip->addFromString("{$prefix}/tests/Unit/SecretTest.php", '<?php // forbidden repo test');

        $zip->close();

        return $outputPath;
    }
}
