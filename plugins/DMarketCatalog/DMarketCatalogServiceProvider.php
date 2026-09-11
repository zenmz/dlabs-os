<?php

namespace App\Plugins\DMarketCatalog;

use Illuminate\Support\ServiceProvider;

/** Admin katalog — tak punya tabel sendiri (pakai tabel MarketStore di App\Licensing\Store), cuma load routes. */
class DMarketCatalogServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
