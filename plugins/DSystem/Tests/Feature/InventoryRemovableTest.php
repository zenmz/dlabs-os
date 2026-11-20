<?php

namespace App\Plugins\DSystem\Tests\Feature;

use App\Plugins\DSystem\Support\DSystemInventory;
use Tests\TestCase;

class InventoryRemovableTest extends TestCase
{
    public function test_inventory_derives_removable_from_manifest_flag(): void
    {
        // control package is created here since a pure core install only has protected bundled packages
        $control = base_path('plugins/ZzUnprotected');

        try {
            mkdir($control.'/frontend', 0755, true);
            file_put_contents($control.'/manifest.json', json_encode([
                'slug' => 'zz-unprotected',
                'name' => 'Zz Unprotected',
                'backend' => 'ZzUnprotected',
                'description' => 'Control package owned by ProtectedPackageTest.',
            ]));
            file_put_contents($control.'/README.md', "# Test control package\n");
            file_put_contents($control.'/frontend/main.js', '// control');

            $plugins = collect($this->app->make(DSystemInventory::class)->all()['plugins'])->keyBy('slug');

            $this->assertFalse($plugins['dmarket']['removable'], 'DMarket is protected — the storefront is the license recovery path.');
            $this->assertFalse($plugins['dsystem']['removable'], 'DSystem is protected via its manifest, not a hardcoded slug check.');

            // if this reads as locked too, the gate rejects everyone and the assertions above prove nothing
            $this->assertTrue(
                $plugins['zz-unprotected']['removable'],
                'A manifest without the protected flag must read as removable.'
            );
        } finally {
            @unlink($control.'/frontend/main.js');
            @rmdir($control.'/frontend');
            @unlink($control.'/manifest.json');
            @unlink($control.'/README.md');
            @rmdir($control);
        }
    }
}
