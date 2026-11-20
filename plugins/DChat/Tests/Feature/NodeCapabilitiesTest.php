<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Plugins\DChat\Support\NodeCapabilities;
use App\Support\PluginLifecycle;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class NodeCapabilitiesTest extends TestCase
{
    use RefreshDatabase;

    public function test_reports_every_promised_key(): void
    {
        $caps = NodeCapabilities::current();

        $this->assertArrayHasKey('kernel_version', $caps);
        $this->assertIsBool($caps['frontend_build']);
        $this->assertIsBool($caps['daemon_runner']);
        $this->assertSame(PHP_OS_FAMILY, $caps['os']);
    }

    /**
     * `sh` exists on every POSIX system and is always inside buildPath. Catches the old `command -v`
     * bug: `command` is a shell builtin and Process::run([...]) uses no shell, so Debian always got false.
     */
    public function test_finds_a_binary_that_exists_and_rejects_one_that_does_not(): void
    {
        $temu = new \ReflectionMethod(NodeCapabilities::class, 'hasExecutable');

        $this->assertTrue($temu->invoke(null, 'sh'), 'sh tak ketemu — deteksi bergantung pada binary luar yang tak ada di semua OS');
        $this->assertFalse($temu->invoke(null, 'binary-yang-pasti-tak-ada-'.uniqid()));
    }

    /** A slashed name is not "a binary on PATH"; rejecting it closes search outside PATH. */
    public function test_slashed_name_is_rejected(): void
    {
        $temu = new \ReflectionMethod(NodeCapabilities::class, 'hasExecutable');

        $this->assertFalse($temu->invoke(null, '/bin/sh'));
        $this->assertFalse($temu->invoke(null, '../bin/sh'));
    }

    /** Toolchain detection must not depend on the process PATH (launchd workers lack nvm). */
    public function test_toolchain_detection_does_not_depend_on_process_path(): void
    {
        $adaNpm = str_contains(
            (string) shell_exec('PATH='.escapeshellarg(app(PluginLifecycle::class)->buildPath()).' command -v npm 2>/dev/null'),
            'npm'
        );

        if (! $adaNpm) {
            $this->markTestSkipped('npm tak terjangkau lewat PluginLifecycle::buildPath() di mesin ini.');
        }

        $pathAsli = getenv('PATH');

        try {
            putenv('PATH=');

            $this->assertTrue(
                NodeCapabilities::current()['frontend_build'],
                'frontend_build ikut PATH proses — seharusnya memakai PluginLifecycle::buildPath()',
            );
        } finally {
            putenv('PATH='.$pathAsli);
        }
    }
}
