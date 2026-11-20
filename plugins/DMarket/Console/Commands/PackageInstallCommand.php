<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Package\ArtifactFetcher;
use App\Plugins\DMarket\Package\PackageInstaller;
use App\Plugins\DMarket\Package\PackageStore;
use Illuminate\Console\Command;
use Throwable;

/** Install a release with verified metadata; fetches bytes first if missing, then transactional install with rollback. */
class PackageInstallCommand extends Command
{
    protected $signature = 'package:install
        {release-id : release_id to install}
        {--from=* : source peer endpoint_id if bytes are not local yet}
        {--file= : install from a local file (still verified against the release)}';

    protected $description = 'Verify and install the artifact of a PackageRelease';

    public function handle(PackageStore $packages, ArtifactFetcher $fetcher, PackageInstaller $installer): int
    {
        $releaseId = (string) $this->argument('release-id');
        $release = $packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            $this->error("Release {$releaseId} is unknown or its metadata is not yet verified on this node.");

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

        $this->info("Installed: {$installed['type']} {$installed['slug']} ({$installed['name']})");

        if ($installed['daemon']) {
            $this->line("This package ships a daemon — run: php artisan daemon:sync --slug={$installed['slug']}");
        }

        $this->line('Run `npm run build` so the frontend assets of this package get built.');

        return self::SUCCESS;
    }
}
