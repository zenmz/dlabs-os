<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;

/**
 * Verifies via `CatalogVerifier` before persisting: missing certs/root policy quarantine, invalid objects are rejected for good.
 * The offer envelope carries the full `SignerEndpointBinding` (no replication forest of its own), so `ingestOffer()` takes it as a parameter.
 */
final class CatalogIngestPipeline
{
    public function __construct(private readonly CatalogVerifier $verifier) {}

    public function ingestProduct(ProductDefinition $product, int $now): IngestResult
    {
        if ($product->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('unknown network_id');
        }
        if ($product->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('unknown schema_version');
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
            return IngestResult::invalid($result->reason ?? 'ProductDefinition rejected by verifier.');
        }

        StoredProductDefinition::fromProductDefinition($product, StoredProductDefinition::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    public function ingestOffer(VendorOffer $offer, SignerEndpointBinding $binding, int $now): IngestResult
    {
        if ($offer->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('unknown network_id');
        }
        if ($offer->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('unknown schema_version');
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
            return IngestResult::invalid($result->reason ?? 'VendorOffer rejected by verifier.');
        }

        StoredVendorOffer::fromVendorOffer($offer, $binding, StoredVendorOffer::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    /**
     * Repeats until no progress.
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
     * Regardless of `verify_status`: quarantined rows of a revoked cert never heal.
     *
     * @return int rows deleted (products + offers)
     */
    public function purgeRevokedCert(string $certId): int
    {
        return StoredProductDefinition::query()->where('publisher_cert_id', $certId)->delete()
            + StoredVendorOffer::query()->where('seller_cert_id', $certId)->delete();
    }
}
