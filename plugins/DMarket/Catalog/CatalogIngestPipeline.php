<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;

/**
 * Ingest MarketStore (32-market-catalog-and-discovery.md) — verifikasi via
 * `CatalogVerifier` SEBELUM persist, pola sama `AuthorityIngestPipeline`.
 * Cert/root-policy belum tiba → QUARANTINE ("belum terverifikasi", bukan
 * ditolak — buyer bisa catch-up nanti). Signature/scope/expired invalid →
 * DITOLAK PERMANEN, tidak dipersist sama sekali (pola `LicenseIngestPipeline`
 * utk kondisi yang tak akan pernah "sembuh" oleh catch-up).
 *
 * CATATAN DESAIN (keputusan sesi ini, bukan literal dari plan):
 * `SignerEndpointBinding` di slice 6A ini TIDAK punya forest replikasi
 * sendiri (beda dari cert/governance event yang lewat AuthorityIngestPipeline)
 * — offer envelope (`CatalogWireCodec::encodeOffer()`) membungkus binding
 * LENGKAP menempel pada offer saat publish, dan `ingestOffer()` menerima
 * binding sebagai parameter alih-alih resolve dari store terpisah. Alasan:
 * plan literal cuma menyebut 2 model baru (StoredProductDefinition +
 * StoredVendorOffer) — menambah forest ketiga utk binding akan melanggar
 * itu tanpa manfaat jelas di MVP (satu seller = operational admin, satu
 * binding per offer). Upgrade ke replikasi independen (§22) tetap mungkin
 * nanti tanpa mengubah kontrak publik verifier (ia cuma butuh objek binding
 * yang VALID, tak peduli dari mana asalnya).
 */
final class CatalogIngestPipeline
{
    public function __construct(private readonly CatalogVerifier $verifier) {}

    public function ingestProduct(ProductDefinition $product, int $now): IngestResult
    {
        if ($product->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('network_id tidak dikenal');
        }
        if ($product->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('schema_version tidak dikenal');
        }

        $contentHash = $product->contentHash();
        if (StoredProductDefinition::query()->whereKey($contentHash)->exists()) {
            return IngestResult::duplicate($contentHash);
        }

        $result = $this->verifier->verifyProduct($product, $now);

        if ($result->isMissing()) {
            StoredProductDefinition::fromProductDefinition($product, StoredProductDefinition::VERIFY_QUARANTINED, $result->missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $result->missingRefs));
        }

        if (! $result->valid) {
            return IngestResult::invalid($result->reason ?? 'ProductDefinition ditolak verifier.');
        }

        StoredProductDefinition::fromProductDefinition($product, StoredProductDefinition::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    public function ingestOffer(VendorOffer $offer, SignerEndpointBinding $binding, int $now): IngestResult
    {
        if ($offer->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('network_id tidak dikenal');
        }
        if ($offer->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('schema_version tidak dikenal');
        }

        $contentHash = $offer->offerHash();
        if (StoredVendorOffer::query()->whereKey($contentHash)->exists()) {
            return IngestResult::duplicate($contentHash);
        }

        $productRow = StoredProductDefinition::query()
            ->where('product_id', $offer->productId)
            ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
            ->orderByDesc('catalog_version')
            ->first();

        if ($productRow === null) {
            $missingRefs = ['product:'.$offer->productId];
            StoredVendorOffer::fromVendorOffer($offer, $binding, StoredVendorOffer::VERIFY_QUARANTINED, $missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $missingRefs));
        }

        $result = $this->verifier->verifyOffer($offer, $binding, $productRow->toProductDefinition(), $now);

        if ($result->isMissing()) {
            StoredVendorOffer::fromVendorOffer($offer, $binding, StoredVendorOffer::VERIFY_QUARANTINED, $result->missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $result->missingRefs));
        }

        if (! $result->valid) {
            return IngestResult::invalid($result->reason ?? 'VendorOffer ditolak verifier.');
        }

        StoredVendorOffer::fromVendorOffer($offer, $binding, StoredVendorOffer::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    /**
     * Reprocess baris quarantined (cert/root-policy/product yang dinanti sudah tiba) —
     * ULANGI sampai tak ada progres lagi, pola sama `LicenseStore::reprocessQuarantine()`.
     *
     * @return IngestResult[]
     */
    public function reprocessQuarantine(int $now): array
    {
        $all = [];

        do {
            $progressed = false;

            foreach (StoredProductDefinition::query()->where('verify_status', StoredProductDefinition::VERIFY_QUARANTINED)->get() as $row) {
                $product = $row->toProductDefinition();
                $row->delete();
                $result = $this->ingestProduct($product, $now);
                $all[] = $result;
                $progressed = $progressed || $result->outcome === IngestOutcome::Valid;
            }

            foreach (StoredVendorOffer::query()->where('verify_status', StoredVendorOffer::VERIFY_QUARANTINED)->get() as $row) {
                $offer = $row->toVendorOffer();
                $binding = $row->toBinding();
                $row->delete();
                $result = $this->ingestOffer($offer, $binding, $now);
                $all[] = $result;
                $progressed = $progressed || $result->outcome === IngestOutcome::Valid;
            }
        } while ($progressed);

        return $all;
    }

    /**
     * Sapu artefak katalog milik cert yang baru dicabut — dipanggil
     * `App\Plugins\DMarket\Listeners\PurgeRevokedCertArtifacts` saat AuthorityEvent
     * `cert-revoke` tersimpan valid.
     *
     * Tanpa memandang `verify_status`: baris quarantined dari cert itu pun
     * tak akan pernah "sembuh" (verifier menolak cert revoked secara permanen),
     * jadi menyisakannya cuma menumpuk sampah yang direprocess selamanya.
     *
     * @return int jumlah baris terhapus (produk + offer)
     */
    public function purgeRevokedCert(string $certId): int
    {
        return StoredProductDefinition::query()->where('publisher_cert_id', $certId)->delete()
            + StoredVendorOffer::query()->where('seller_cert_id', $certId)->delete();
    }
}
