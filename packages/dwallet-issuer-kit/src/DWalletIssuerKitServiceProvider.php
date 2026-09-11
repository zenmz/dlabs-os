<?php

namespace DLabs\DWalletIssuerKit;

use DLabs\DWalletIssuerKit\Console\Commands\WalletEpochRotateCommand;
use DLabs\DWalletIssuerKit\Console\Commands\WalletForkSimulateCommand;
use DLabs\DWalletIssuerKit\Console\Commands\WalletMemberAddCommand;
use DLabs\DWalletIssuerKit\Console\Commands\WalletMemberJoinCommand;
use DLabs\DWalletIssuerKit\Console\Commands\WalletMemberStatusCommand;
use DLabs\DWalletIssuerKit\Console\Commands\WalletPublishCommand;
use DLabs\DWalletIssuerKit\Console\Commands\WalletRegisterCommand;
use Illuminate\Support\ServiceProvider;

/**
 * Sisi penerbit DWallet — package Composer lokal, **bukan** plugin DLabsOS (tak
 * ada manifest.json, tak pernah kena `plugin:uninstall`).
 *
 * Pemisahannya mengikuti preseden licensing (`docs/00-reference/60-licensing.md`)
 * dan alasannya sama: sisi VERIFIKASI wajib hidup di `app/Wallet/` supaya setiap
 * node bisa memeriksa sendiri tanpa memasang perkakas penerbit, sementara sisi
 * PENERBIT tidak boleh ikut hilang saat plugin dicopot dan harus tetap bisa
 * dipanggil dari CLI saat ceremony.
 */
class DWalletIssuerKitServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadMigrationsFrom(__DIR__.'/../database/migrations');

        if ($this->app->runningInConsole()) {
            $this->commands([
                WalletRegisterCommand::class,
                WalletMemberAddCommand::class,
                WalletMemberJoinCommand::class,
                WalletMemberStatusCommand::class,
                WalletEpochRotateCommand::class,
                WalletPublishCommand::class,
                // Perkakas uji, tetap terdaftar tapi menolak jalan tanpa
                // `DWALLET_ALLOW_FORK_SIMULATION=1` — lihat docblock-nya.
                WalletForkSimulateCommand::class,
            ]);
        }
    }
}
