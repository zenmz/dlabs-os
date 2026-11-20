<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Package\ArtifactFetcher;
use App\Plugins\DMarket\Package\PackageStore;
use Illuminate\Console\Command;

/** Fetch and verify artifact bytes; stops before install (`package:install`) so the operator can check bytes first. */
class PackageFetchCommand extends Command
{
    protected $signature = 'package:fetch
        {release-id : release_id whose bytes to fetch}
        {--from=* : peer endpoint_id believed to hold the bytes (e.g. the seller); repeatable}
        {--file= : read from a local file (HTTPS download/USB stick) instead of the network}';

    protected $description = 'Fetch and verify artifact bytes of a PackageRelease';

    public function handle(PackageStore $packages, ArtifactFetcher $fetcher): int
    {
        $releaseId = (string) $this->argument('release-id');
        $release = $packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            $this->error("Release {$releaseId} is unknown or its metadata is not yet verified on this node.");
            $this->line('Run `php artisan catalog:catch-up` first so the release metadata and issuer cert arrive.');

            return self::FAILURE;
        }

        if ($packages->isWithdrawn($releaseId)) {
            $this->error("Release {$releaseId} was WITHDRAWN by the publisher — new installs are blocked.");

            return self::FAILURE;
        }

        $this->line("Product  : {$release->productId} {$release->version}");
        $this->line("Artifact : {$release->artifactHash} ({$release->artifactSize} bytes)");

        $result = $fetcher->fetch($release, (array) $this->option('from'), $this->option('file'));

        foreach ($result->attempts as $attempt) {
            $this->line("  · {$attempt}");
        }

        if (! $result->ok) {
            $this->error($result->reason);

            return self::FAILURE;
        }

        $this->info("Verified from {$result->source}");
        $this->line($result->path);
        $this->line("Install with: php artisan package:install {$releaseId}");

        return self::SUCCESS;
    }
}
