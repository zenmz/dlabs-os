<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\PackageRepoGuard;
use App\Support\PluginPackager;
use App\Support\ProtectedPackage;
use App\Support\WidgetLayout;
use App\Support\WindowLayout;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Artisan;

class WidgetUninstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'widget:uninstall {slug : Slug of the widget to uninstall}
        {--force : Skip confirmation}
        {--purge : Also roll back migrations of this widget (DROPs tables — destructive, data is lost)}
        {--no-rebuild : Skip the automatic rebuild (build/reload)}
        {--discard-repo : Delete even if the package folder has unpushed git work}';

    protected $description = 'Uninstall an installed widget from this installation (deletes its package folder)';

    public function handle(PluginPackager $packager): int
    {
        $slug = $this->argument('slug');
        $manifestPath = $this->findManifestPath($slug);

        if (! $manifestPath) {
            $this->error("Widget \"{$slug}\" is not installed (no manifest.json under widgets/*).");

            return self::FAILURE;
        }

        $packageDir = dirname($manifestPath);

        // Check protection before touching anything, same rule as plugins.
        if (ProtectedPackage::fromManifestPath($manifestPath)) {
            $this->error(ProtectedPackage::reason($slug));

            return self::FAILURE;
        }

        // The folder may be the package's own repo clone; unpushed work is unrecoverable once deleted.
        if (! $this->option('discard-repo') && $pending = PackageRepoGuard::pendingWork($packageDir)) {
            $this->error(PackageRepoGuard::reason($slug, $packageDir, $pending));

            return self::FAILURE;
        }

        $manifest = json_decode((string) file_get_contents($manifestPath), true);
        $migrationsDir = is_dir("{$packageDir}/database/migrations") ? "{$packageDir}/database/migrations" : null;
        $hasDaemon = is_array($manifest) && ! empty($manifest['daemon']);

        $this->warn("Will delete package folder: {$packageDir}");
        if ($hasDaemon) {
            $this->line("  including the daemon (+ launchd + storage/daemons/{$slug} artifact)");
        }

        if (! $this->option('force') && ! $this->confirm("Continue uninstalling widget \"{$slug}\"?", false)) {
            $this->line('Cancelled.');

            return self::SUCCESS;
        }

        // Rollback must precede file deletion (needs down() from the migration files).
        if ($migrationsDir) {
            $rel = str_replace(base_path().'/', '', $migrationsDir);
            if ($this->option('purge')) {
                $this->warn("Rolling back migrations (DROP tables): {$rel}");
                Artisan::call('migrate:reset', ['--path' => $rel, '--force' => true], $this->output);
            } else {
                $this->warn('This widget has migrations — tables are NOT dropped. Use --purge to drop, or manually:');
                $this->line("  php artisan migrate:reset --path={$rel} --force");
            }
        }

        $packager->remove($packageDir);

        // Prune orphan entries from the widget_layout Setting.
        if (WidgetLayout::remove($slug)) {
            $this->line("Grid position entry of widget \"{$slug}\" removed from the layout.");
        }

        // A widget may also open windows (e.g. metrics → System Monitor).
        if (WindowLayout::remove($slug)) {
            $this->line("Windows of widget \"{$slug}\" removed from the layout.");
        }

        // Runs after the manifest is gone, so discover() sees the daemon as an orphan and the sweep releases it.
        if ($hasDaemon) {
            Artisan::call('daemon:sync', ['--slug' => $slug, '--purge' => true], $this->output);
        }

        $this->info("Widget \"{$slug}\" uninstalled successfully.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild skipped (--no-rebuild). Run when ready: composer dump-autoload && npm run build && php artisan octane:reload');

            return self::SUCCESS;
        }

        return $this->runRebuild() ? self::SUCCESS : self::FAILURE;
    }

    private function findManifestPath(string $slug): ?string
    {
        foreach (glob(base_path('widgets/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (is_array($manifest) && ($manifest['slug'] ?? null) === $slug) {
                return $path;
            }
        }

        return null;
    }
}
