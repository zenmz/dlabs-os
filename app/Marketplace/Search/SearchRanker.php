<?php

namespace App\Marketplace\Search;

use App\Marketplace\Reputation\ReputationScorer;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\SearchResult;
use App\Services\P2pService;
use Throwable;

/**
 * Peringkat hasil pencarian = relevansi teks × bobot kepercayaan.
 *
 * Kenapa bukan relevansi murni: listing gratis dibuat, jadi peringkat yang hanya
 * mengukur kecocokan teks otomatis dimenangkan oleh siapa pun yang memasang paling
 * banyak listing (32-market-catalog-and-discovery.md §"Search fan-out"). Bobot
 * kepercayaan membuat jumlah listing tak bisa menggantikan hubungan sosial.
 *
 * **Bahan yang dipakai**: status `trusted` kontak (QR/neighbor), apakah penjualnya
 * sudah diikuti, jarak hop jawaban, dan — sejak M4 — skor `TradeReceipt` penjualnya
 * lewat `ReputationScorer`. Suku reputasi masuk sebagai PENGALI lembut, bukan
 * pengganti: penjual baru tanpa kesaksian tetap muncul apa adanya.
 *
 * Skor ini LOKAL dan tak pernah otoritatif — dua node boleh melihat urutan berbeda
 * untuk penjual yang sama (38-reputation-and-trust-graph.md §3).
 */
final class SearchRanker
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly MerchantSubscriptions $subscriptions,
        private readonly ListingMatcher $matcher,
        private readonly ReputationScorer $reputation,
    ) {}

    /**
     * @param  SearchResult[]  $rows
     * @return RankedResult[] terurut skor menurun
     */
    public function rank(array $rows, string $terms, ?int $now = null): array
    {
        $now ??= time();
        $trusted = $this->trustedContacts();
        $known = $this->knownContacts();

        $ranked = [];
        foreach ($rows as $row) {
            try {
                $listing = $row->toListing();
            } catch (Throwable) {
                continue;
            }

            [$weight, $reason] = $this->weight($row, $trusted, $known);
            $relevance = $this->matcher->relevance($listing, $terms);

            // Suku reputasi (M4) — seam yang memang disiapkan sejak M2. Penjual
            // tanpa kesaksian TIDAK dihukum: `rankFactor()` mengembalikan 1.0, dan
            // ketiadaan skor bukan tanda buruk.
            $reputation = $this->reputation->scoreFor($row->seller_endpoint_id, $now);
            if ($reputation->hasScore()) {
                $reason .= sprintf(' · reputasi %+.2f', $reputation->score);
            }

            $ranked[] = new RankedResult($row, $listing, round($relevance * $weight * $reputation->rankFactor(), 4), $reason);
        }

        usort($ranked, fn (RankedResult $a, RankedResult $b) => $b->score <=> $a->score);

        return $ranked;
    }

    /**
     * @param  string[]  $trusted
     * @param  string[]  $known
     * @return array{0: float, 1: string}
     */
    private function weight(SearchResult $row, array $trusted, array $known): array
    {
        // Penjual yang sudah diikuti adalah pilihan pemakainya sendiri — tak ada
        // sinyal yang lebih kuat dari itu.
        if ($this->subscriptions->isFollowing($row->seller_endpoint_id)) {
            return [1.0, 'penjual yang kamu ikuti'];
        }

        if (in_array($row->answered_by, $trusted, true)) {
            return [0.9, 'dijawab kontak tepercaya'];
        }

        if (in_array($row->answered_by, $known, true)) {
            return [0.6, 'dijawab kontakmu'];
        }

        // Jawaban yang datang lewat perelay: penjawabnya bukan siapa-siapa bagimu.
        return [$row->hop > 0 ? 0.3 : 0.4, $row->hop > 0 ? 'lewat perelay' : 'penjawab tak dikenal'];
    }

    /** @return string[] */
    private function trustedContacts(): array
    {
        return $this->contactField(fn (array $c) => ($c['trusted'] ?? false) === true);
    }

    /** @return string[] */
    private function knownContacts(): array
    {
        return $this->contactField(fn (array $c) => true);
    }

    /**
     * @param  callable(array): bool  $filter
     * @return string[]
     */
    private function contactField(callable $filter): array
    {
        try {
            $contacts = $this->p2p->listContacts();
        } catch (Throwable) {
            // Daemon mati saat membaca hasil bukan alasan menyembunyikan hasilnya —
            // yang hilang cuma bobotnya.
            return [];
        }

        return array_values(array_filter(array_map(
            fn (array $c) => $filter($c) ? ($c['endpoint_id'] ?? null) : null,
            $contacts,
        )));
    }
}
