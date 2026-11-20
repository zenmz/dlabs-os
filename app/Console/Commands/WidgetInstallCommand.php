<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\PluginPackager;
use Illuminate\Console\Command;
use RuntimeException;

class WidgetInstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'widget:install {zip : Path to the .zip produced by widget:pack} {--force : Overwrite an existing widget} {--no-rebuild : Skip the automatic rebuild (build/migrate/daemon/reload)}';

    protected $description = 'Install a widget from a widget:pack .zip into this installation';

    public function handle(PluginPackager $packager): int
    {
        $zipPath = $this->argument('zip');

        if (! is_file($zipPath)) {
            $this->error("File not found: {$zipPath}");

            return self::FAILURE;
        }

        try {
            $result = $packager->import(
                $zipPath,
                base_path('widgets'),
                (bool) $this->option('force'),
                // Folder name may derive from the slug; a pure-frontend zip is valid.
                requireBackend: false,
                kernelVersion: config('workspace.kernel_version'),
            );
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Widget \"{$result['name']}\" ({$result['slug']}) installed successfully.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild skipped (--no-rebuild). Daemons (if any) are NOT built/registered yet. Run when ready: php artisan daemon:sync && npm run build && php artisan octane:reload');

            return self::SUCCESS;
        }

        return $this->runRebuild() ? self::SUCCESS : self::FAILURE;
    }
}
