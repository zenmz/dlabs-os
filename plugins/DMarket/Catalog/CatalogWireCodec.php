<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Cert\SignerEndpointBinding;

/** Offer envelopes embed the full `SignerEndpointBinding`; the verifier checks `signer_endpoint_binding_hash` against it. */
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
