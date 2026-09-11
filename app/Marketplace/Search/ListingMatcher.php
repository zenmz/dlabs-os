<?php

namespace App\Marketplace\Search;

use App\Marketplace\Listing\Listing;

/**
 * Pencocokan teks lokal atas listing yang tersimpan.
 *
 * SQLite FTS sengaja TIDAK dipakai: jumlah listing di satu node kecil (dibatasi
 * `ListingLimits::MAX_ACTIVE_PER_SELLER` per penjual yang diikuti), sedangkan FTS
 * menambah tabel bayangan yang harus dijaga tetap sinkron dengan store append-only —
 * ongkos pemeliharaan yang tak sebanding.
 */
final class ListingMatcher
{
    /**
     * @param  Listing[]  $listings
     * @return Listing[] yang mengandung SEMUA kata kunci (AND, bukan OR)
     */
    public function match(array $listings, string $terms, ?string $category = null): array
    {
        $words = $this->words($terms);
        if ($words === []) {
            return [];
        }

        return array_values(array_filter(
            $listings,
            function (Listing $listing) use ($words, $category) {
                if ($category !== null && $category !== '' && mb_strtolower($listing->category) !== mb_strtolower($category)) {
                    return false;
                }

                $haystack = mb_strtolower($listing->title.' '.$listing->description.' '.$listing->category);

                foreach ($words as $word) {
                    if (! str_contains($haystack, $word)) {
                        return false;
                    }
                }

                return true;
            }
        ));
    }

    /**
     * Relevansi teks 0..1 — kata di JUDUL bernilai lebih dari kata yang cuma muncul
     * di deskripsi, supaya penjual tak bisa memenangkan peringkat dengan menumpuk
     * kata kunci di badan teks.
     */
    public function relevance(Listing $listing, string $terms): float
    {
        $words = $this->words($terms);
        if ($words === []) {
            return 0.0;
        }

        $title = mb_strtolower($listing->title);
        $body = mb_strtolower($listing->description.' '.$listing->category);

        $score = 0.0;
        foreach ($words as $word) {
            if (str_contains($title, $word)) {
                $score += 1.0;
            } elseif (str_contains($body, $word)) {
                $score += 0.4;
            }
        }

        return $score / count($words);
    }

    /** @return string[] */
    private function words(string $terms): array
    {
        $normalized = mb_strtolower(trim($terms));

        return array_values(array_filter(preg_split('/\s+/', $normalized) ?: []));
    }
}
