<?php

namespace App\Plugins\DMarketReleasePublishing;

use Illuminate\Support\ServiceProvider;

/**
 * Panel Publikasi Release — tak punya tabel sendiri (pakai forest package di
 * `App\Licensing\Store\Models\StoredPackage*`), cuma load routes.
 */
class DMarketReleasePublishingServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
