<?php

namespace App\Plugins\DMarketReseller;

use Illuminate\Support\ServiceProvider;

/**
 * Portal operasional milik RESELLER sendiri. Tak punya tabel/model sendiri —
 * semuanya bersandar pada forest lisensi/governance core (`app/Licensing/`)
 * dan engine penerbitan di `packages/dmarket-licensing-kit`.
 */
class DMarketResellerServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
