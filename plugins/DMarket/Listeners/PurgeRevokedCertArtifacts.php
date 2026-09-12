<?php

namespace App\Plugins\DMarket\Listeners;

use App\Events\CertRevoked;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Package\PackageIngestPipeline;

/**
 * Cert dicabut ⇒ artefak yang lahir dari cert itu ikut lenyap.
 *
 * Sebelum ini revocation hanya berlaku SAAT INGEST: `CatalogVerifier` menolak
 * offer/produk dari cert ter-revoke, tapi baris yang terlanjur `valid` tak
 * pernah dinilai ulang (`reprocessQuarantine()` cuma menyapu yang quarantined).
 * Cert yang dicabut BELAKANGAN karenanya tak menutup apa pun: offer-nya tetap
 * tampil di storefront dan tetap bisa dipesan.
 *
 * Disapu, bukan ditandai — supaya state akhirnya identik dengan kalau revoke
 * datang lebih dulu (ingest memang tak pernah mempersist baris invalid). Kalau
 * byte-nya datang lagi lewat feed, verifier menolaknya lagi.
 */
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
