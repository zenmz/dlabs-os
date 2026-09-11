<?php

namespace App\Marketplace\Store;

use App\Marketplace\Listing\Listing;
use App\Marketplace\Store\Models\StoredListing;
use Illuminate\Database\Eloquent\Builder;

/**
 * Facade baca listing — paralel `Catalog\MarketStore`.
 *
 * Store ini append-only: satu `listing_id` bisa punya banyak baris (satu per
 * versi). Semua method di sini menyajikan **versi tertinggi** dan menyembunyikan
 * yang lama; barisnya tetap disimpan supaya riwayat harga/klaim penjual tak
 * menguap begitu saja saat ada sengketa.
 */
final class ListingStore
{
    /** Versi tertinggi satu listing, apa pun statusnya (termasuk `retired`). */
    public function byId(string $listingId): ?Listing
    {
        return $this->latestRowFor($listingId)?->toListing();
    }

    /** Versi tertinggi yang statusnya masih `active` — null kalau sudah ditarik penjualnya. */
    public function activeById(string $listingId): ?Listing
    {
        $listing = $this->byId($listingId);

        return $listing?->isActive() === true ? $listing : null;
    }

    /**
     * @return Listing[] listing aktif satu penjual, terbaru dulu
     */
    public function bySeller(string $sellerEndpointId): array
    {
        return $this->latestPerListing(
            StoredListing::query()->where('seller_endpoint_id', $sellerEndpointId)
        );
    }

    /** @return Listing[] seluruh listing aktif yang tersimpan, terbaru dulu */
    public function active(): array
    {
        return $this->latestPerListing(StoredListing::query());
    }

    /** Buang cache listing satu penjual — dipakai saat berhenti mengikuti. BUKAN delete domain. */
    public function forgetSeller(string $sellerEndpointId): int
    {
        return StoredListing::query()->where('seller_endpoint_id', $sellerEndpointId)->delete();
    }

    private function latestRowFor(string $listingId): ?StoredListing
    {
        return StoredListing::query()
            ->where('listing_id', $listingId)
            ->orderByDesc('listing_version')
            ->first();
    }

    /**
     * @param  Builder<StoredListing>  $query
     * @return Listing[]
     */
    private function latestPerListing($query): array
    {
        $rows = $query->orderByDesc('listing_version')->orderByDesc('published_at')->get();

        $latest = [];
        foreach ($rows as $row) {
            // Baris pertama per listing_id = versi tertinggi (query sudah terurut).
            $latest[$row->listing_id] ??= $row;
        }

        return array_values(array_map(
            fn (StoredListing $row) => $row->toListing(),
            array_filter($latest, fn (StoredListing $row) => $row->status === Listing::STATUS_ACTIVE),
        ));
    }
}
