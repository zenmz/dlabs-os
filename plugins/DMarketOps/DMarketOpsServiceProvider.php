<?php

namespace App\Plugins\DMarketOps;

use App\Plugins\DMarketOps\Services\EloquentSigningRequestQueue;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestQueue;
use Illuminate\Support\ServiceProvider;

/**
 * Plugin ini punya tabel queue sendiri (`dmarket_ops_signing_requests`) —
 * provider load migration DAN routes.
 *
 * Binding `SigningRequestQueue` adalah cara plugin lain (DMarketReseller,
 * DMarketReleasePublishing) mengajukan cert tanpa mengenal kelas plugin ini:
 * mereka hanya kenal interface milik kit, dan memeriksa `app()->bound(...)`
 * dulu supaya tetap jalan kalau plugin ini tak terpasang di node.
 */
class DMarketOpsServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->app->bind(SigningRequestQueue::class, EloquentSigningRequestQueue::class);
    }

    public function boot(): void
    {
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
