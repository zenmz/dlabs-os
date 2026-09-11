<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\PluginPackager;
use Illuminate\Console\Command;
use RuntimeException;

class WidgetInstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'widget:install {zip : Path file .zip hasil widget:pack} {--force : Timpa widget yang sudah ada} {--no-rebuild : Lewati rebuild otomatis (build/migrate/daemon/reload)}';

    protected $description = 'Install widget dari file .zip hasil widget:pack ke instalasi ini';

    public function handle(PluginPackager $packager): int
    {
        $zipPath = $this->argument('zip');

        if (! is_file($zipPath)) {
            $this->error("File tidak ditemukan: {$zipPath}");

            return self::FAILURE;
        }

        try {
            $result = $packager->import(
                $zipPath,
                base_path('widgets'),
                (bool) $this->option('force'),
                // Widget: nama folder boleh diturunkan dari slug — zip pure-frontend valid.
                requireBackend: false,
                kernelVersion: config('workspace.kernel_version'),
            );
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Widget \"{$result['name']}\" ({$result['slug']}) berhasil di-install.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild dilewati (--no-rebuild). Daemon (bila ada) BELUM di-build/daftar. Jalankan saat siap: php artisan daemon:sync && npm run build && php artisan octane:reload');

            return self::SUCCESS;
        }

        // Rebuild (termasuk daemon:sync) — build daemon + daftar launchd otomatis, bukan manual.
        return $this->runRebuild() ? self::SUCCESS : self::FAILURE;
    }
}
