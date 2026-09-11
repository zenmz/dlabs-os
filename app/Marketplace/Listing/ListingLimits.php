<?php

namespace App\Marketplace\Listing;

/**
 * Batas yang ditegakkan SISI PENERIMA (52-marketplace/00-listing-and-seller.md
 * §"Kendali spam ada di sisi PENERIMA").
 *
 * Karena listing gratis dibuat dan tak ada gerbang penerbitan, satu-satunya yang
 * bisa dikendalikan adalah apa yang node ini simpan. Batas ini ditegakkan saat
 * INGEST, bukan saat tampil — objek yang melewatinya tak usah disimpan sama
 * sekali, kalau tidak penyimpanan tetap habis walau UI-nya rapi.
 *
 * Angkanya default v1 (boleh diubah), bukan invariant keamanan.
 */
final class ListingLimits
{
    public const int MAX_TITLE = 150;

    public const int MAX_DESCRIPTION = 4000;

    public const int MAX_MEDIA = 8;

    public const int MAX_SHIPPING_REGIONS = 32;

    public const int MAX_CATEGORY = 64;

    /** Listing AKTIF yang disimpan per penjual — versi lama & yang retired tak dihitung. */
    public const int MAX_ACTIVE_PER_SELLER = 200;
}
