<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Package\ArtifactFetcher;
use App\Plugins\DMarket\Package\PackageInstaller;
use App\Plugins\DMarket\Package\PackageStore;
use Illuminate\Console\Command;
use Throwable;

/**
 * Pasang release yang metadatanya sudah terverifikasi. Byte diambil dulu kalau
 * belum ada (jalur `package:fetch` yang sama), lalu dipasang lewat
 * `PluginPackager::import()` — install transaksional dengan rollback.
 */
class PackageInstallCommand extends Command
{
    protected $signature = 'package:install
        {release-id : release_id yang mau dipasang}
        {--from=* : endpoint_id peer sumber byte kalau belum ada lokal}
        {--file= : pasang dari file lokal (tetap diverifikasi terhadap release)}';

    protected $description = 'Verifikasi + pasang artifact sebuah PackageRelease';

    public function handle(PackageStore $packages, ArtifactFetcher $fetcher, PackageInstaller $installer): int
    {
        $releaseId = (string) $this->argument('release-id');
        $release = $packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            $this->error("Release {$releaseId} tak dikenal atau metadatanya belum terverifikasi di node ini.");

            return self::FAILURE;
        }

        $fetched = $fetcher->fetch($release, (array) $this->option('from'), $this->option('file'));

        foreach ($fetched->attempts as $attempt) {
            $this->line("  · {$attempt}");
        }

        if (! $fetched->ok) {
            $this->error($fetched->reason);

            return self::FAILURE;
        }

        try {
            $installed = $installer->install($release, $fetched->path);
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Terpasang: {$installed['type']} {$installed['slug']} ({$installed['name']})");

        if ($installed['daemon']) {
            $this->line("Paket ini membawa daemon — jalankan: php artisan daemon:sync --slug={$installed['slug']}");
        }

        $this->line('Jalankan `npm run build` supaya aset frontend paket ini ikut ter-build.');

        return self::SUCCESS;
    }
}
