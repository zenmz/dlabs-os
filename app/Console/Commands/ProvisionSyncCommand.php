<?php

namespace App\Console\Commands;

use App\Support\PluginProvisioner;
use Illuminate\Console\Command;
use RuntimeException;

/** Runs plugin-declared OS prerequisite provisioning; idempotence is the plugin script's job. */
class ProvisionSyncCommand extends Command
{
    protected $signature = 'provision:sync
        {--slug= : Limit to one plugin}
        {--teardown : Run teardown (uninstall prerequisites) instead of provisioning}';

    protected $description = 'Provision plugin-owned OS prerequisites (nginx/db/supervisor/etc.) outside the core installer';

    public function handle(PluginProvisioner $provisioner): int
    {
        try {
            $summary = $provisioner->sync($this->option('slug') ?: null, (bool) $this->option('teardown'));
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        if (empty($summary)) {
            $this->info('No plugin needs provisioning.');

            return self::SUCCESS;
        }

        foreach ($summary as $slug => $action) {
            $this->line("  <info>{$slug}</info>: {$action}");
        }

        return self::SUCCESS;
    }
}
