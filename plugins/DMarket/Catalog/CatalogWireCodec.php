<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Cert\SignerEndpointBinding;

/**
 * Envelope wire dikirim lewat `feed()` topic MarketStore (payload opaque
 * bytes kernel), pola sama `App\Licensing\Store\WireCodec` tapi domain
 * katalog. Offer envelope MEMBUNGKUS `SignerEndpointBinding` LENGKAP
 * langsung di sampingnya — bukan menunjuk hash lalu resolve terpisah —
 * karena binding belum punya forest replikasi sendiri di slice 6A ini
 * (lihat catatan desain di `CatalogIngestPipeline`).
 * `signer_endpoint_binding_hash` di payload offer tetap dipakai sebagai
 * bukti tamper-evident: verifier mencocokkan hash itu terhadap
 * `contentHash()` binding terlampir.
 */
final class CatalogWireCodec
{
    public const string KIND_PRODUCT = 'product-definition';

    public const string KIND_OFFER = 'vendor-offer';

    public static function encodeProduct(ProductDefinition $product): array
    {
        return [
            'kind' => self::KIND_PRODUCT,
            'data' => $product->toArray(),
        ];
    }

    public static function encodeOffer(VendorOffer $offer, SignerEndpointBinding $binding): array
    {
        return [
            'kind' => self::KIND_OFFER,
            'data' => $offer->toArray(),
            'signer_endpoint_binding' => $binding->toArray(),
        ];
    }

    /** @return ProductDefinition|array{offer: VendorOffer, binding: SignerEndpointBinding}|null */
    public static function decodeEnvelope(array $frame): ProductDefinition|array|null
    {
        $data = $frame['data'] ?? null;
        if (! is_array($data)) {
            return null;
        }

        return match ($frame['kind'] ?? null) {
            self::KIND_PRODUCT => ProductDefinition::fromArray($data),
            self::KIND_OFFER => is_array($frame['signer_endpoint_binding'] ?? null) ? [
                'offer' => VendorOffer::fromArray($data),
                'binding' => SignerEndpointBinding::fromArray($frame['signer_endpoint_binding']),
            ] : null,
            default => null,
        };
    }
}
