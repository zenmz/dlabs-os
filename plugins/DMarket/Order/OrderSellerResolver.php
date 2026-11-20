<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderVertical;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use Illuminate\Database\Eloquent\Builder;

/** Resolves an order's seller cert locally, never from a counterparty-sent field. */
final class OrderSellerResolver
{
    public function sellerCertIdOf(OrderRecord $record): ?string
    {
        $stored = $record->seller_cert_id;
        if ($stored !== null && $stored !== '') {
            return $stored;
        }

        return self::certIdFromOfferHash(($record->request_json ?? [])['offer_hash'] ?? null);
    }

    public static function certIdFromOfferHash(?string $offerHash): ?string
    {
        if ($offerHash === null || $offerHash === '') {
            return null;
        }

        return StoredVendorOffer::query()->whereKey($offerHash)->value('seller_cert_id');
    }

    /**
     * One subquery rather than per-row lookups; `whereNull` keeps the JSON path to legacy rows only.
     *
     * @param  string[]  $certIds
     */
    public static function licenseInboxFor(array $certIds): Builder
    {
        return OrderRecord::query()
            ->where('role', 'seller')
            ->where('vertical', OrderVertical::License->value)
            ->where(fn (Builder $q) => $q
                ->whereIn('seller_cert_id', $certIds)
                ->orWhere(fn (Builder $inner) => $inner
                    ->whereNull('seller_cert_id')
                    ->whereIn('request_json->offer_hash', StoredVendorOffer::query()
                        ->whereIn('seller_cert_id', $certIds)
                        ->select('content_hash'))))
            ->latest();
    }

    // License orders whose seller cannot be resolved here; surfaced separately instead of silently hidden
    public static function licenseInboxUnknown(): Builder
    {
        return OrderRecord::query()
            ->where('role', 'seller')
            ->where('vertical', OrderVertical::License->value)
            ->whereNull('seller_cert_id')
            ->whereNotIn('request_json->offer_hash', StoredVendorOffer::query()->select('content_hash'))
            ->latest();
    }
}
