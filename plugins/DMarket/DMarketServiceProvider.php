<?php

namespace App\Plugins\DMarket;

use Illuminate\Support\ServiceProvider;

/**
 * Sisi Buyer — tak punya tabel sendiri (pakai `dmarket_orders`/
 * `license_entitlement_cache` milik `packages/dmarket-licensing-kit`/
 * `App\Licensing\Store`), jadi provider cuma load routes.
 */
class DMarketServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
