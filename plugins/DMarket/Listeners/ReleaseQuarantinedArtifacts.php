<?php

namespace App\Plugins\DMarket\Listeners;

use App\Events\AuthorityEventStored;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Package\PackageIngestPipeline;

/** A cert arriving via the license feed never touches CatalogFeedIngestListener, so this bridge releases quarantined offers/releases waiting on it. */
class ReleaseQuarantinedArtifacts
{
    public function __construct(
        private readonly CatalogIngestPipeline $catalog,
        private readonly PackageIngestPipeline $packages,
    ) {}

    public function handle(AuthorityEventStored $event): void
    {
        $now = time();

        $this->catalog->reprocessQuarantine($now);
        $this->packages->reprocessQuarantine($now);
    }
}
