<?php

namespace DLabs\DMarketLicensingKit;

use App\Licensing\License\PayloadVault;
use DLabs\DMarketLicensingKit\Console\Commands\CatalogPublishOfferCommand;
use DLabs\DMarketLicensingKit\Console\Commands\CatalogPublishProductCommand;
use DLabs\DMarketLicensingKit\Console\Commands\KeyBackupCommand;
use DLabs\DMarketLicensingKit\Console\Commands\KeyIssueCommand;
use DLabs\DMarketLicensingKit\Console\Commands\KeyRestoreCommand;
use DLabs\DMarketLicensingKit\Console\Commands\KeyRewrapCommand;
use DLabs\DMarketLicensingKit\Console\Commands\KeyRotateCommand;
use DLabs\DMarketLicensingKit\Console\Commands\KeyUnlockCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseBundleExportCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseBundleImportCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseBundleSendCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseIssueCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseMigrateCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseRenewCommand;
use DLabs\DMarketLicensingKit\Console\Commands\LicenseRevokeCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderAcceptCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderApproveCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderCancelCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderExpireCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderRejectCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderReportPaymentCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderStatusCommand;
use DLabs\DMarketLicensingKit\Console\Commands\OrderSubmitCommand;
use DLabs\DMarketLicensingKit\Console\Commands\RootCeremonyAggregateCommand;
use DLabs\DMarketLicensingKit\Console\Commands\RootShareExportRecoveryCommand;
use DLabs\DMarketLicensingKit\Console\Commands\RootShareGenerateCommand;
use DLabs\DMarketLicensingKit\Issuance\VaultPayloads;
use DLabs\DMarketLicensingKit\Package\ArtifactStore;
use Illuminate\Support\ServiceProvider;

/**
 * Engine role-agnostic penerbitan lisensi DMarket — package Composer lokal
 * (`packages/dmarket-licensing-kit/`), BUKAN plugin DLabsOS (tak ada
 * manifest.json/window, tak pernah kena `plugin:uninstall`). Perilaku
 * command di sini identik siapa pun penjalannya (admin/reseller) —
 * dibedakan dari cert yang di-resolve dari key yang di-unlock, bukan dari
 * plugin mana yang menjalankan. Detail rasional: docs/00-reference/60-licensing.md.
 */
class DMarketLicensingKitServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->mergeConfigFrom(__DIR__.'/../config/dmarket-licensing-kit.php', 'dmarket-licensing-kit');

        $this->app->bind(PayloadVault::class, VaultPayloads::class);

        // ArtifactStore butuh path eksplisit — di-resolve dari config supaya
        // test bisa mengarahkannya ke direktori sementara.
        $this->app->singleton(ArtifactStore::class, fn ($app) => new ArtifactStore(
            $app['config']->get('dmarket-licensing-kit.artifacts.path', storage_path('app/dmarket/artifacts')),
        ));
    }

    public function boot(): void
    {
        $this->loadMigrationsFrom(__DIR__.'/../database/migrations');
        $this->mergeConfigFrom(__DIR__.'/../config/dmarket-licensing-kit.php', 'dmarket-licensing-kit');

        if ($this->app->runningInConsole()) {
            $this->commands([
                KeyIssueCommand::class,
                KeyUnlockCommand::class,
                KeyRewrapCommand::class,
                KeyRotateCommand::class,
                KeyBackupCommand::class,
                KeyRestoreCommand::class,
                RootShareGenerateCommand::class,
                RootShareExportRecoveryCommand::class,
                RootCeremonyAggregateCommand::class,
                LicenseIssueCommand::class,
                LicenseRenewCommand::class,
                LicenseRevokeCommand::class,
                LicenseMigrateCommand::class,
                LicenseBundleExportCommand::class,
                LicenseBundleImportCommand::class,
                LicenseBundleSendCommand::class,
                OrderSubmitCommand::class,
                OrderAcceptCommand::class,
                OrderReportPaymentCommand::class,
                OrderApproveCommand::class,
                OrderExpireCommand::class,
                OrderRejectCommand::class,
                OrderCancelCommand::class,
                OrderStatusCommand::class,
                CatalogPublishProductCommand::class,
                CatalogPublishOfferCommand::class,
            ]);
        }
    }
}
