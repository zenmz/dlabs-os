<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\PluginPackager;
use App\Support\PluginProvisioner;
use Illuminate\Console\Command;
use RuntimeException;

class PluginInstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'plugin:install {zip : Path file .zip hasil plugin:pack} {--force : Timpa plugin yang sudah ada} {--no-rebuild : Lewati rebuild otomatis (build/migrate/reload)}';

    protected $description = 'Install plugin dari file .zip hasil plugin:pack ke instalasi ini';

    public function handle(PluginPackager $packager, PluginProvisioner $provisioner): int
    {
        $zipPath = $this->argument('zip');

        if (! is_file($zipPath)) {
            $this->error("File tidak ditemukan: {$zipPath}");

            return self::FAILURE;
        }

        try {
            $result = $packager->import(
                $zipPath,
                base_path('plugins'),
                (bool) $this->option('force'),
                kernelVersion: config('workspace.kernel_version'),
            );
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Plugin \"{$result['name']}\" ({$result['slug']}) berhasil di-install.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild dilewati (--no-rebuild). Jalankan manual saat siap: php artisan plugin:install ... (tanpa flag) atau composer dump-autoload && npm run build && php artisan migrate && php artisan octane:reload');

            return self::SUCCESS;
        }

        if (! $this->runRebuild()) {
            return self::FAILURE;
        }

        // Provisioning prasyarat OS (kalau plugin mendeklarasikan) — no-op utk plugin tanpa blok
        // provision. Terpisah dari rebuild karena mahal + butuh sudo (nginx/db/supervisor).
        $provisioned = $provisioner->sync($result['slug']);
        if (! empty($provisioned[$result['slug']])) {
            $this->newLine();
            $this->info("Provisioning \"{$result['slug']}\": {$provisioned[$result['slug']]}");
        }

        return self::SUCCESS;
    }
}
