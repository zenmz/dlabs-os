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

    protected $signature = 'plugin:install {zip : Path to the .zip produced by plugin:pack} {--force : Overwrite an existing plugin} {--no-rebuild : Skip the automatic rebuild (build/migrate/reload)}';

    protected $description = 'Install a plugin from a plugin:pack .zip into this installation';

    public function handle(PluginPackager $packager, PluginProvisioner $provisioner): int
    {
        $zipPath = $this->argument('zip');

        if (! is_file($zipPath)) {
            $this->error("File not found: {$zipPath}");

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

        $this->info("Plugin \"{$result['name']}\" ({$result['slug']}) installed successfully.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild skipped (--no-rebuild). Run manually when ready: php artisan plugin:install ... (without the flag) or composer dump-autoload && npm run build && php artisan migrate && php artisan octane:reload');

            return self::SUCCESS;
        }

        if (! $this->runRebuild()) {
            return self::FAILURE;
        }

        // Separate from rebuild: expensive and needs sudo (nginx/db/supervisor).
        $provisioned = $provisioner->sync($result['slug']);
        if (! empty($provisioned[$result['slug']])) {
            $this->newLine();
            $this->info("Provisioning \"{$result['slug']}\": {$provisioned[$result['slug']]}");
        }

        return self::SUCCESS;
    }
}
