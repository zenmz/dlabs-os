<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;

/** Query facade returning only verified objects from non-revoked certs; the revoked filter backs up the purge listener. */
final class MarketStore
{
    public function __construct(
        private readonly CatalogIngestPipeline $pipeline,
        private readonly CertResolver $certResolver,
    ) {}

    /** Latest verified ProductDefinition for this product_id. */
    public function verifiedProduct(string $productId): ?ProductDefinition
    {
        $row = StoredProductDefinition::query()
            ->where('product_id', $productId)
            ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
            ->whereNotIn('publisher_cert_id', $this->certResolver->revokedCertIds())
            ->orderByDesc('catalog_version')
            ->first();

        return $row?->toProductDefinition();
    }

    /**
     * @return ProductDefinition[] highest verified version of each product_id.
     */
    public function verifiedProducts(): array
    {
        return StoredProductDefinition::query()
            ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
            ->whereNotIn('publisher_cert_id', $this->certResolver->revokedCertIds())
            ->orderBy('product_id')
            ->orderByDesc('catalog_version')
            ->get()
            ->unique('product_id')
            ->map(fn (StoredProductDefinition $row) => $row->toProductDefinition())
            ->values()
            ->all();
    }

    public function verifiedOfferByHash(string $offerHash): ?VendorOffer
    {
        $row = StoredVendorOffer::query()
            ->whereKey($offerHash)
            ->where('verify_status', StoredVendorOffer::VERIFY_VALID)
            ->whereNotIn('seller_cert_id', $this->certResolver->revokedCertIds())
            ->first();

        return $row?->toVendorOffer();
    }

    /** offer_id is the human identifier the buyer picks, distinct from the content-addressed offer_hash. */
    public function verifiedOfferById(string $offerId): ?VendorOffer
    {
        $row = StoredVendorOffer::query()
            ->where('offer_id', $offerId)
            ->where('verify_status', StoredVendorOffer::VERIFY_VALID)
            ->whereNotIn('seller_cert_id', $this->certResolver->revokedCertIds())
            ->first();

        return $row?->toVendorOffer();
    }

    /** @return VendorOffer[] verified offers of one product_id within valid_from..valid_until. */
    public function offersForProduct(string $productId, int $now): array
    {
        return StoredVendorOffer::query()
            ->where('product_id', $productId)
            ->where('verify_status', StoredVendorOffer::VERIFY_VALID)
            ->whereNotIn('seller_cert_id', $this->certResolver->revokedCertIds())
            ->where('valid_from', '<=', $now)
            ->where('valid_until', '>=', $now)
            ->get()
            ->map(fn (StoredVendorOffer $row) => $row->toVendorOffer())
            ->all();
    }

    /** @return IngestResult[] */
    public function reprocessQuarantine(int $now): array
    {
        return $this->pipeline->reprocessQuarantine($now);
    }

    // uses the same gate as `verified*()` so the summary never overstates what is buyable
    public function statusSummary(): array
    {
        $revoked = $this->certResolver->revokedCertIds();

        return [
            'products_valid' => StoredProductDefinition::query()->where('verify_status', StoredProductDefinition::VERIFY_VALID)->whereNotIn('publisher_cert_id', $revoked)->count(),
            'products_quarantined' => StoredProductDefinition::query()->where('verify_status', StoredProductDefinition::VERIFY_QUARANTINED)->count(),
            'offers_valid' => StoredVendorOffer::query()->where('verify_status', StoredVendorOffer::VERIFY_VALID)->whereNotIn('seller_cert_id', $revoked)->count(),
            'offers_quarantined' => StoredVendorOffer::query()->where('verify_status', StoredVendorOffer::VERIFY_QUARANTINED)->count(),
        ];
    }
}
