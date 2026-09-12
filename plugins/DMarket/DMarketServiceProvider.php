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

/**
 * App Store DLabsOS — tempat lisensi dibeli, diaktifkan, dan paketnya dipasang.
 *
 * Dikirim bersama core dan `protected` karena ia jalur pemulihan: saat lisensi
 * bermasalah, di sinilah ia dibeli ulang.
 */
class DMarketServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        // Di sinilah lisensi yang dibeli benar-benar disimpan, jadi di sini pula
        // vault payload privat node ini hidup — core cuma punya kontraknya.
        $this->app->bind(PayloadVault::class, VaultPayloads::class);
    }

    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');

        // Katalog & rilis datang lewat feed gossip; order lisensi dan bundle
        // lewat mailbox. Vertikal barang berbagi app mailbox order yang sama
        // tapi punya listener sendiri di paket DMarketGoods.
        Event::listen(P2pInboundEvent::class, CatalogFeedIngestListener::class);
        Event::listen(P2pInboundEvent::class, LicenseOrderMailboxListener::class);
        Event::listen(P2pInboundEvent::class, LicenseBundleMailboxListener::class);

        // Cert dicabut ⇒ artefak katalog/paket dari cert itu ikut lenyap; cert
        // yang baru tiba ⇒ artefak yang menunggunya keluar dari quarantine.
        // Keduanya lewat event core: `Licensing\Store` tak boleh tahu lapisan
        // katalog ada, apalagi sejak lapisan itu tinggal di paket ini.
        Event::listen(CertRevoked::class, PurgeRevokedCertArtifacts::class);
        Event::listen(AuthorityEventStored::class, ReleaseQuarantinedArtifacts::class);

        // Byte artifact rilis yang sudah terverifikasi wajib tetap dipin di
        // daemon; core mengagregasi lewat registry tanpa tahu paket ini ada.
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
