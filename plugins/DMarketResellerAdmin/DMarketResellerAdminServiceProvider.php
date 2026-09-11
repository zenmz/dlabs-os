<?php

namespace App\Plugins\DMarketResellerAdmin;

use App\Plugins\DMarketResellerAdmin\Console\Commands\ResellerCascadeRevokeCommand;
use App\Plugins\DMarketResellerAdmin\Console\Commands\ResellerTopupCommand;
use Illuminate\Support\ServiceProvider;

/**
 * Delegasi reseller (Admin → Reseller): top-up kuota & cascade-revoke, lewat
 * CLI maupun HTTP. Keduanya memanggil `GovernanceIssuanceService` yang sama —
 * UI bukan jalur kedua dengan aturan sendiri.
 */
class DMarketResellerAdminServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');

        if ($this->app->runningInConsole()) {
            $this->commands([
                ResellerTopupCommand::class,
                ResellerCascadeRevokeCommand::class,
            ]);
        }
    }
}
