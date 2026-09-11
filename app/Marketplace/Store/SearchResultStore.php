<?php

namespace App\Marketplace\Store;

use App\Marketplace\Listing\Listing;
use App\Marketplace\Search\SearchLimits;
use App\Marketplace\Store\Models\SearchQueryRecord;
use App\Marketplace\Store\Models\SearchResult;
use Illuminate\Database\QueryException;

/**
 * Simpanan hasil pencarian — fana, berkuota, dan TIDAK menyentuh `ListingStore`
 * (lihat migration `dmarket_search_results` untuk alasannya).
 */
final class SearchResultStore
{
    /**
     * @return bool true kalau baris benar-benar tersimpan (false = kuota penuh atau
     *              listing itu sudah ada di hasil query yang sama)
     */
    public function store(SearchQueryRecord $record, Listing $listing, string $answeredBy, int $hop, int $now): bool
    {
        if ($record->results_count >= SearchLimits::MAX_RESULTS_PER_QUERY) {
            return false;
        }

        try {
            SearchResult::fromListing($listing, $record->query_id, $answeredBy, $hop, $now)->save();
        } catch (QueryException) {
            // Unique (query_id, content_hash): jawaban yang sama sampai lewat dua
            // jalur. Bukan kesalahan — memang begitulah fan-out bekerja.
            return false;
        }

        $record->increment('results_count');

        return true;
    }

    /** @return SearchResult[] */
    public function forQuery(string $queryId): array
    {
        return SearchResult::query()
            ->where('query_id', $queryId)
            ->orderBy('hop')
            ->orderByDesc('received_at')
            ->get()
            ->all();
    }

    /** @return SearchResult[] hasil pencarian yang menunjuk satu penjual, lintas query */
    public function forSeller(string $sellerEndpointId): array
    {
        return SearchResult::query()
            ->where('seller_endpoint_id', $sellerEndpointId)
            ->orderByDesc('received_at')
            ->get()
            ->all();
    }

    /** @return string[] endpoint penjual yang muncul di hasil satu query */
    public function sellersInQuery(string $queryId): array
    {
        return SearchResult::query()
            ->where('query_id', $queryId)
            ->distinct()
            ->pluck('seller_endpoint_id')
            ->all();
    }

    /**
     * Buang query kedaluwarsa beserta hasilnya. Dipanggil di awal tiap pencarian —
     * lebih murah dan lebih jujur daripada scheduler tersendiri untuk data yang
     * memang tak dimaksudkan bertahan.
     */
    public function purgeExpired(int $now): int
    {
        $expired = SearchQueryRecord::query()->where('expires_at', '<', $now)->pluck('query_id')->all();
        if ($expired === []) {
            return 0;
        }

        SearchResult::query()->whereIn('query_id', $expired)->delete();

        return SearchQueryRecord::query()->whereIn('query_id', $expired)->delete();
    }
}
