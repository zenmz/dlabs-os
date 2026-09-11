<?php

namespace App\Marketplace\Listing;

use App\Licensing\Canonical;

/**
 * Feed PER-PENJUAL (32-market-catalog-and-discovery.md §"Dua model distribusi").
 *
 * Berbeda dari katalog lisensi yang memakai satu feed global: dengan feed global,
 * tiap node menyimpan & menggosipkan seluruh listing sedunia — biayanya tumbuh
 * mengikuti jumlah listing global, bukan minat pemakainya. Di sini kamu hanya
 * berlangganan feed penjual yang kamu ikuti.
 */
final class ListingTopic
{
    public const string APP = 'dmarket-listing';

    public static function feedId(string $networkId, string $sellerEndpointId): string
    {
        return Canonical::sha256Hex('dlabsos-dmarket-seller-v1:'.$networkId.$sellerEndpointId);
    }
}
