<?php

namespace App\Console\Commands;

use App\Support\PluginProvisioner;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * Jalankan provisioning prasyarat OS milik plugin (script provision.sh yang dideklarasikan di
 * manifest). Dipanggil sekali di akhir bin/install.sh, dan oleh plugin:install saat plugin
 * berblok-provision baru dipasang. Idempoten — skrip plugin yang menjaga tak mengulang kerja.
 */
class ProvisionSyncCommand extends Command
{
    protected $signature = 'provision:sync
        {--slug= : Batasi ke satu plugin}
        {--teardown : Jalankan teardown (uninstall prasyarat) alih-alih provision}';

    protected $description = 'Provisioning prasyarat OS milik plugin (nginx/db/supervisor/dll) di luar core installer';

    public function handle(PluginProvisioner $provisioner): int
    {
        try {
            $summary = $provisioner->sync($this->option('slug') ?: null, (bool) $this->option('teardown'));
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        if (empty($summary)) {
            $this->info('Tidak ada plugin yang butuh provisioning.');

            return self::SUCCESS;
        }

        foreach ($summary as $slug => $action) {
            $this->line("  <info>{$slug}</info>: {$action}");
        }

        return self::SUCCESS;
    }
}
