<?php

namespace App\Plugins\DMarket\Listeners;

use App\Events\AuthorityEventStored;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Package\PackageIngestPipeline;

/**
 * Cert governance yang baru tiba bisa MEMBUKA gembok offer/product katalog dan
 * release package yang sedang menunggu `cert:...`.
 *
 * Feed katalog dan feed lisensi jalan di topic terpisah, jadi cert yang datang
 * lewat feed LISENSI tidak pernah menyentuh `CatalogFeedIngestListener` — tanpa
 * jembatan ini, offer bisa nyangkut quarantine sampai ada event katalog lain
 * tiba atau catch-up dijalankan manual.
 */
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
