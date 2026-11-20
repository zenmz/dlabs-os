<?php

namespace Tests\Feature\Plugins;

use Tests\TestCase;

/** The manifest flag `"protected": true` must really block removal, and the refusal must come BEFORE migrations roll back or files are deleted. */
class ProtectedPackageTest extends TestCase
{
    public function test_protected_plugin_cannot_be_removed_even_with_force(): void
    {
        $this->artisan('plugin:uninstall', ['slug' => 'dmarket', '--force' => true])
            ->assertExitCode(1);

        // Not just the exit code: the package must still be intact in place.
        $this->assertFileExists(base_path('plugins/DMarket/manifest.json'));
        $this->assertDirectoryExists(base_path('plugins/DMarket/frontend'));
    }

    public function test_regular_plugin_is_not_locked(): void
    {
        // An uninstalled slug fails because it is "not installed", NOT because it is protected; proves the gate does not refuse everyone.
        $this->artisan('plugin:uninstall', ['slug' => 'plugin-yang-tak-pernah-ada', '--force' => true])
            ->expectsOutputToContain('is not installed')
            ->assertExitCode(1);
    }
}
