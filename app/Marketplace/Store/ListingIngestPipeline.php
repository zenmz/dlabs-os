<?php

namespace App\Marketplace\Store;

use App\Licensing\Store\IngestResult;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Listing\ListingLimits;
use App\Marketplace\Listing\ListingVerifier;
use App\Marketplace\Store\Models\StoredListing;

/**
 * Ingest listing marketplace — verifikasi SEBELUM persist, pola sama
 * `CatalogIngestPipeline`, **tanpa quarantine**.
 *
 * Katalog lisensi meng-quarantine karena objeknya menunggu cert tiba lewat
 * catch-up. Listing tak menunggu apa pun: ia self-signed dan seluruh bahan
 * verifikasinya ada di dalam objeknya sendiri. Jadi hasilnya cuma valid /
 * duplikat / ditolak — menyalin quarantine ke sini hanya akan jadi mesin yang tak
 * pernah menyala, plus tempat penampung sampah yang tak ada yang membersihkan.
 *
 * Gerbang tambahan yang TIDAK ada di katalog: penjualnya wajib diikuti. Tanpa itu
 * siapa pun bisa membanjiri store node ini dengan objek yang valid secara
 * kriptografis tapi tak pernah diminta.
 */
final class ListingIngestPipeline
{
    public function __construct(
        private readonly ListingVerifier $verifier,
        private readonly MerchantSubscriptions $subscriptions,
    ) {}

    public function ingest(Listing $listing, int $now): IngestResult
    {
        $contentHash = $listing->contentHash();

        if (StoredListing::query()->whereKey($contentHash)->exists()) {
            return IngestResult::duplicate($contentHash);
        }

        if (! $this->subscriptions->isFollowing($listing->sellerEndpointId)) {
            return IngestResult::invalid('Penjual tidak diikuti node ini — listing tak disimpan.');
        }

        $result = $this->verifier->verify($listing);
        if (! $result->valid) {
            return IngestResult::invalid($result->reason ?? 'Listing ditolak verifier.');
        }

        if ($this->wouldExceedSellerQuota($listing)) {
            return IngestResult::invalid(
                'Kuota listing aktif penjual ini penuh ('.ListingLimits::MAX_ACTIVE_PER_SELLER.') — listing tak disimpan.'
            );
        }

        StoredListing::fromListing($listing)->save();

        return IngestResult::valid($contentHash);
    }

    /**
     * Versi baru dari listing yang SUDAH disimpan tak menghabiskan kuota — kalau
     * dihitung, penjual yang rajin memperbarui harga akan terkunci sendiri padahal
     * jumlah barangnya tak bertambah.
     */
    private function wouldExceedSellerQuota(Listing $listing): bool
    {
        $sudahDikenal = StoredListing::query()
            ->where('seller_endpoint_id', $listing->sellerEndpointId)
            ->where('listing_id', $listing->listingId)
            ->exists();

        if ($sudahDikenal) {
            return false;
        }

        $aktif = StoredListing::query()
            ->where('seller_endpoint_id', $listing->sellerEndpointId)
            ->where('status', Listing::STATUS_ACTIVE)
            ->distinct()
            ->count('listing_id');

        return $aktif >= ListingLimits::MAX_ACTIVE_PER_SELLER;
    }
}
