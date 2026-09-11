<?php

namespace App\Plugins\DMarketGovernance;

use App\Plugins\DMarketGovernance\Console\Commands\GovernanceCertAggregateStructCommand;
use App\Plugins\DMarketGovernance\Console\Commands\GovernanceCertIssueCommand;
use App\Plugins\DMarketGovernance\Console\Commands\GovernanceCertSignStructCommand;
use App\Plugins\DMarketGovernance\Console\Commands\GovernanceRootAggregatePublishCommand;
use App\Plugins\DMarketGovernance\Console\Commands\GovernanceRootDraftCommand;
use App\Plugins\DMarketGovernance\Console\Commands\GovernanceRootSignShareCommand;
use Illuminate\Support\ServiceProvider;

/**
 * Plugin ini TIDAK punya migration/model sendiri — semua tabel & mesin
 * penerbitan generik sudah dipegang `packages/dmarket-licensing-kit`
 * (dipasang lewat bootstrap/providers.php, di luar PluginManager). Provider
 * ini mendaftarkan command CLI role-eksklusif Root Council (governance root
 * ceremony orchestration: draft/sign-share/aggregate-publish + cert
 * sign-struct/aggregate-struct/issue) — root private key tak pernah masuk
 * browser/server, signing selalu via CLI offline.
 */
class DMarketGovernanceServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');

        if ($this->app->runningInConsole()) {
            $this->commands([
                GovernanceRootDraftCommand::class,
                GovernanceRootSignShareCommand::class,
                GovernanceRootAggregatePublishCommand::class,
                GovernanceCertIssueCommand::class,
                GovernanceCertSignStructCommand::class,
                GovernanceCertAggregateStructCommand::class,
            ]);
        }
    }
}
