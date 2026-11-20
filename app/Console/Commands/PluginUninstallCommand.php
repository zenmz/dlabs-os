<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\DesktopIcons;
use App\Support\DockOrder;
use App\Support\PackageRepoGuard;
use App\Support\PluginPackager;
use App\Support\PluginProvisioner;
use App\Support\ProtectedPackage;
use App\Support\WindowLayout;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Artisan;

class PluginUninstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'plugin:uninstall {slug : Slug of the plugin to uninstall}
        {--force : Skip confirmation}
        {--purge : Also roll back migrations of this plugin (DROPs tables — destructive, data is lost)}
        {--no-rebuild : Skip the automatic rebuild (build/reload)}
        {--discard-repo : Delete even if the package folder has unpushed git work}';

    protected $description = 'Uninstall an installed plugin from this installation (deletes its package folder)';

    public function handle(PluginPackager $packager, PluginProvisioner $provisioner): int
    {
        $slug = $this->argument('slug');
        $manifestPath = $this->findManifestPath($slug);

        if (! $manifestPath) {
            $this->error("Plugin \"{$slug}\" is not installed (no manifest.json under plugins/*).");

            return self::FAILURE;
        }

        // Check protection before touching anything.
        if (ProtectedPackage::fromManifestPath($manifestPath)) {
            $this->error(ProtectedPackage::reason($slug));

            return self::FAILURE;
        }

        $packageDir = dirname($manifestPath);

        // The folder may be the package's own repo clone; unpushed work is unrecoverable once deleted.
        if (! $this->option('discard-repo') && $pending = PackageRepoGuard::pendingWork($packageDir)) {
            $this->error(PackageRepoGuard::reason($slug, $packageDir, $pending));

            return self::FAILURE;
        }

        $migrationsDir = is_dir("{$packageDir}/database/migrations") ? "{$packageDir}/database/migrations" : null;

        $this->warn("Will delete package folder: {$packageDir}");

        if (! $this->option('force') && ! $this->confirm("Continue uninstalling plugin \"{$slug}\"?", false)) {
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
                $this->warn('This plugin has migrations — tables are NOT dropped. Use --purge to drop, or manually:');
                $this->line("  php artisan migrate:reset --path={$rel} --force");
            }
        }

        // Before remove(): the teardown script lives in the plugin folder about to be deleted.
        if ($provisioner->teardown($slug)) {
            $this->line("Prerequisite teardown for plugin \"{$slug}\" executed.");
        }

        $packager->remove($packageDir);

        // Prune orphan slugs from the dock_order Setting.
        if (DockOrder::remove($slug)) {
            $this->line("Slug \"{$slug}\" removed from the dock order.");
        }

        if (DockOrder::removeHidden($slug)) {
            $this->line("Slug \"{$slug}\" removed from the hidden dock list.");
        }

        if (DesktopIcons::remove($slug)) {
            $this->line("Desktop shortcuts of plugin \"{$slug}\" removed.");
        }

        // Prune orphan entries from the window_layout Setting.
        if (WindowLayout::remove($slug)) {
            $this->line("Windows of plugin \"{$slug}\" removed from the layout.");
        }

        $this->info("Plugin \"{$slug}\" uninstalled successfully.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild skipped (--no-rebuild). Run manually when ready: composer dump-autoload && npm run build && php artisan octane:reload');

            return self::SUCCESS;
        }

        return $this->runRebuild() ? self::SUCCESS : self::FAILURE;
    }

    private function findManifestPath(string $slug): ?string
    {
        foreach (glob(base_path('plugins/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (is_array($manifest) && ($manifest['slug'] ?? null) === $slug) {
                return $path;
            }
        }

        return null;
    }
}
