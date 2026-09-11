<?php

namespace App\Plugins\DMarketOrderApproval;

use Illuminate\Support\ServiceProvider;

/** Sisi seller (approval) — tak punya tabel sendiri (pakai `dmarket_orders`), cuma load routes. */
class DMarketOrderApprovalServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
