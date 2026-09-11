<?php

namespace App\Marketplace\Listing;

/**
 * Amplop wire listing di feed penjual. Bentuknya sengaja dibuat ber-`kind`
 * eksplisit (bukan menebak dari bentuk payload) supaya feed yang sama bisa
 * membawa tipe objek marketplace lain nanti — `TradeReceipt` (M4) paling dekat —
 * tanpa memaksa penerima menebak.
 */
final class ListingWireCodec
{
    public const string KIND_LISTING = 'listing';

    public static function encode(Listing $listing): array
    {
        return ['kind' => self::KIND_LISTING, 'listing' => $listing->toArray()];
    }

    /** Kembalikan null kalau amplop bukan listing / rusak — pemanggil mengabaikannya diam-diam. */
    public static function decode(array $envelope): ?Listing
    {
        if (($envelope['kind'] ?? null) !== self::KIND_LISTING || ! is_array($envelope['listing'] ?? null)) {
            return null;
        }

        try {
            return Listing::fromArray($envelope['listing']);
        } catch (\Throwable) {
            return null;
        }
    }
}
