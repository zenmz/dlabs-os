<?php

namespace App\Plugins\DMarket\Listeners;

use App\Events\CertRevoked;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Package\PackageIngestPipeline;

/** Revoked cert purges its already-valid artifacts (ingest-time revocation never re-evaluates stored rows); purged rather than flagged to match revoke-first state. */
class PurgeRevokedCertArtifacts
{
    public function __construct(
        private readonly CatalogIngestPipeline $catalog,
        private readonly PackageIngestPipeline $packages,
    ) {}

    public function handle(CertRevoked $event): void
    {
        $this->catalog->purgeRevokedCert($event->certId);
        $this->packages->purgeRevokedCert($event->certId);
    }
}
