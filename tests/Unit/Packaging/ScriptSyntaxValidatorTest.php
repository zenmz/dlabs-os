<?php

namespace Tests\Unit\Packaging;

use App\Support\Release\ScriptSyntaxValidator;
use PHPUnit\Framework\TestCase;

class ScriptSyntaxValidatorTest extends TestCase
{
    private ScriptSyntaxValidator $validator;

    protected function setUp(): void
    {
        parent::setUp();
        $this->validator = new ScriptSyntaxValidator;
    }

    public function test_valid_powershell_passes(): void
    {
        $validScript = <<<'POWERSHELL'
$ErrorActionPreference = "Stop"
$appDir = $PSScriptRoot

Write-Host "Menginstal DLabs Core..."

& "$appDir\runtime\php.exe" "$appDir\artisan" env:init --force
& "$appDir\runtime\php.exe" "$appDir\artisan" migrate --force
& "$appDir\runtime\php.exe" "$appDir\artisan" runner:install

Write-Host "Selesai!"
POWERSHELL;

        $errors = $this->validator->validatePowerShell($validScript);
        $this->assertEmpty($errors, 'A valid PowerShell script should produce no errors: '.implode(', ', $errors));
    }

    public function test_powershell_detects_unbalanced_braces(): void
    {
        $broken = <<<'POWERSHELL'
$ErrorActionPreference = "Stop"
$appDir = $PSScriptRoot
if ($true) {
    & "$appDir\runtime\php.exe" "$appDir\artisan" env:init --force
    & "$appDir\runtime\php.exe" "$appDir\artisan" migrate --force
    & "$appDir\runtime\php.exe" "$appDir\artisan" runner:install
POWERSHELL;

        $errors = $this->validator->validatePowerShell($broken);
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, 'Unbalanced braces')));
    }

    public function test_powershell_detects_missing_required_elements(): void
    {
        $incomplete = <<<'POWERSHELL'
Write-Host "Instalasi polos tanpa preferensi dan bootstrap"
POWERSHELL;

        $errors = $this->validator->validatePowerShell($incomplete);
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, '$PSScriptRoot')));
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, '$ErrorActionPreference')));
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, 'env:init')));
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, 'migrate --force')));
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, 'runner:install')));
    }

    public function test_posix_shell_valid_and_invalid(): void
    {
        $valid = <<<'BASH'
#!/bin/sh
set -eu

echo "Installing..."
BASH;
        $this->assertEmpty($this->validator->validatePosixShell($valid));

        $noShebang = "set -eu\necho 'hello'";
        $errors = $this->validator->validatePosixShell($noShebang);
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, 'Shebang')));

        $noSafeMode = "#!/bin/sh\necho 'hello'";
        $errors = $this->validator->validatePosixShell($noSafeMode);
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, 'safe mode')));
    }

    public function test_cmd_shim_validation(): void
    {
        $valid = '@"%~dp0php.exe" %*';
        $this->assertEmpty($this->validator->validateCmdShim($valid));

        $invalid = '@"C:\php\php.exe" %*';
        $errors = $this->validator->validateCmdShim($invalid);
        $this->assertNotEmpty($errors);
        $this->assertTrue(collect($errors)->contains(fn ($e) => str_contains($e, '%~dp0')));
    }
}
