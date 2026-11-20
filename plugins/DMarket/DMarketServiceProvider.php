<?php

namespace App\Plugins\DMarket;

use App\Events\AuthorityEventStored;
use App\Events\CertRevoked;
use App\Events\P2pInboundEvent;
use App\Licensing\License\PayloadVault;
use App\Plugins\DMarket\Console\Commands\CatalogCatchUpCommand;
use App\Plugins\DMarket\Console\Commands\LicenseBundleImportCommand;
use App\Plugins\DMarket\Console\Commands\OrderCancelCommand;
use App\Plugins\DMarket\Console\Commands\OrderReportPaymentCommand;
use App\Plugins\DMarket\Console\Commands\OrderStatusCommand;
use App\Plugins\DMarket\Console\Commands\OrderSubmitCommand;
use App\Plugins\DMarket\Console\Commands\PackageFetchCommand;
use App\Plugins\DMarket\Console\Commands\PackageInstallCommand;
use App\Plugins\DMarket\Console\Commands\PackageMirrorCommand;
use App\Plugins\DMarket\Listeners\CatalogFeedIngestListener;
use App\Plugins\DMarket\Listeners\LicenseBundleMailboxListener;
use App\Plugins\DMarket\Listeners\LicenseOrderMailboxListener;
use App\Plugins\DMarket\Listeners\PurgeRevokedCertArtifacts;
use App\Plugins\DMarket\Listeners\ReleaseQuarantinedArtifacts;
use App\Plugins\DMarket\Order\VaultPayloads;
use App\Plugins\DMarket\Package\PackageStore;
use App\Support\PinnedBlobRegistry;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

/** DLabsOS App Store; `protected` because it is the recovery path for re-buying a broken license. */
class DMarketServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        // purchased licenses are stored here, so this node's private payload vault lives here too (core only owns the contract)
        $this->app->bind(PayloadVault::class, VaultPayloads::class);
    }

    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');

        // catalog and releases arrive via gossip feed, orders and bundles via mailbox; the goods vertical has its own listener in DMarketGoods
        Event::listen(P2pInboundEvent::class, CatalogFeedIngestListener::class);
        Event::listen(P2pInboundEvent::class, LicenseOrderMailboxListener::class);
        Event::listen(P2pInboundEvent::class, LicenseBundleMailboxListener::class);

        // core events keep `Licensing\Store` unaware of the catalog layer: revoked cert purges its artifacts, new cert releases quarantined ones
        Event::listen(CertRevoked::class, PurgeRevokedCertArtifacts::class);
        Event::listen(AuthorityEventStored::class, ReleaseQuarantinedArtifacts::class);

        // verified release artifact bytes must stay pinned in the daemon; core aggregates via registry
        $this->app->make(PinnedBlobRegistry::class)->register(
            'rilis terverifikasi DMarket',
            fn () => array_map(
                fn ($release) => $release->artifactHash,
                $this->app->make(PackageStore::class)->allVerifiedReleases(),
            ),
        );

        if ($this->app->runningInConsole()) {
            $this->commands([
                CatalogCatchUpCommand::class,
                PackageFetchCommand::class,
                PackageInstallCommand::class,
                PackageMirrorCommand::class,
                OrderSubmitCommand::class,
                OrderReportPaymentCommand::class,
                OrderCancelCommand::class,
                OrderStatusCommand::class,
                LicenseBundleImportCommand::class,
            ]);
        }
    }
}
