<?php

namespace App\Marketplace\Reputation;

use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\StoredTradeReceipt;
use App\Marketplace\Store\ReputationStore;
use App\Services\P2pService;
use Throwable;

/**
 * Skor reputasi dihitung **LOKAL**, tak pernah global
 * (38-reputation-and-trust-graph.md §3).
 *
 * Kenapa lokal: skor global butuh satu pihak yang menghitung dan menyatakannya —
 * itu server pusat, persis yang dihindari — dan sekaligus jadi target manipulasi
 * tunggal. Konsekuensinya jujur: dua orang bisa melihat angka berbeda untuk penjual
 * yang sama.
 *
 * Anti-sybil-nya ada di **bobot jarak sosial**, bukan di "satu identitas satu suara"
 * (identitas P2P gratis dibuat). Seribu identitas kolusi yang tak tersambung ke
 * trust graph seseorang praktis tak menggerakkan angka yang ia lihat.
 */
final class ReputationScorer
{
    public function __construct(
        private readonly ReputationStore $store,
        private readonly P2pService $p2p,
        private readonly MerchantSubscriptions $subscriptions,
    ) {}

    public function scoreFor(string $subjectEndpointId, int $now): ReputationScore
    {
        $rows = $this->store->about($subjectEndpointId);

        $trusted = $this->contactIds(fn (array $c) => ($c['trusted'] ?? false) === true);
        $known = $this->contactIds(fn (array $c) => true);

        $totalWeight = 0.0;
        $weighted = 0.0;
        $strangerWeight = 0.0;
        $strangerWeighted = 0.0;
        $full = 0;
        $claims = 0;
        $unanswered = 0;
        $seenPerWitness = [];
        $witnesses = [];

        foreach ($rows as $row) {
            $witnesses[$row->witness_endpoint_id] = true;

            if (! $row->has_countersignature) {
                // Kesaksian sepihak: disimpan & ditampilkan sebagai klaim, TIDAK
                // dihitung — pihak ketiga tak punya cara memeriksa transaksinya nyata.
                $claims++;
                if ($row->isUnanswered($now)) {
                    $unanswered++;
                }

                continue;
            }

            $full++;
            $seenPerWitness[$row->witness_endpoint_id] = ($seenPerWitness[$row->witness_endpoint_id] ?? 0) + 1;

            [$weight, $terhubung] = $this->witnessWeight($row->witness_endpoint_id, $trusted, $known);

            // Saturasi: kesaksian ke-4 dst dari penyaksi yang sama diredam, supaya
            // "bakar reputasi" lewat banyak transaksi kecil tak sepadan ongkosnya.
            if ($seenPerWitness[$row->witness_endpoint_id] > ReputationLimits::SATURATION_AFTER) {
                $weight *= ReputationLimits::SATURATION_FACTOR;
            }

            if ($terhubung) {
                $totalWeight += $weight;
                $weighted += $weight * $this->value($row);
            } else {
                $strangerWeight += $weight;
                $strangerWeighted += $weight * $this->value($row);
            }
        }

        // Seluruh orang asing bersama-sama dibatasi, bukan hanya satu per satu.
        // Tanpa ini serangan sybil menang lewat jumlah: 1.000 × 0,05 mengalahkan
        // satu kontak tepercaya dua puluh kali lipat (terbukti di uji sybil).
        if ($strangerWeight > ReputationLimits::STRANGER_TOTAL_CAP) {
            $strangerWeighted *= ReputationLimits::STRANGER_TOTAL_CAP / $strangerWeight;
            $strangerWeight = ReputationLimits::STRANGER_TOTAL_CAP;
        }

        $totalWeight += $strangerWeight;
        $weighted += $strangerWeighted;

        return new ReputationScore(
            subjectEndpointId: $subjectEndpointId,
            score: $totalWeight > 0.0 ? round($weighted / $totalWeight, 4) : null,
            full: $full,
            claims: $claims,
            unanswered: $unanswered,
            witnesses: count($witnesses),
        );
    }

    /** Nilai satu kesaksian, -1..1. */
    private function value(StoredTradeReceipt $row): float
    {
        return match ($row->outcome) {
            TradeReceipt::OUTCOME_DISPUTED => -1.0,
            TradeReceipt::OUTCOME_CANCELLED => 0.0,
            // Selesai tanpa rating tetap sinyal positif — transaksinya tuntas dan
            // kedua pihak mengakuinya; ia cuma tak sekuat pujian eksplisit.
            default => $row->rating === null ? 0.5 : ($row->rating - 3) / 2,
        };
    }

    /**
     * @param  string[]  $trusted
     * @param  string[]  $known
     * @return array{0: float, 1: bool} bobot + apakah penyaksinya terhubung ke jaringanku
     */
    private function witnessWeight(string $witness, array $trusted, array $known): array
    {
        if (in_array($witness, $trusted, true)) {
            return [ReputationLimits::WEIGHT_TRUSTED_CONTACT, true];
        }

        if (in_array($witness, $known, true)) {
            return [ReputationLimits::WEIGHT_KNOWN_CONTACT, true];
        }

        if ($this->subscriptions->isFollowing($witness)) {
            return [ReputationLimits::WEIGHT_FOLLOWED_MERCHANT, true];
        }

        return [ReputationLimits::WEIGHT_STRANGER, false];
    }

    /**
     * @param  callable(array): bool  $filter
     * @return string[]
     */
    private function contactIds(callable $filter): array
    {
        try {
            $contacts = $this->p2p->listContacts();
        } catch (Throwable) {
            // Daemon mati bukan alasan mengarang skor; yang hilang cuma bobotnya.
            return [];
        }

        return array_values(array_filter(array_map(
            fn (array $c) => $filter($c) ? ($c['endpoint_id'] ?? null) : null,
            $contacts,
        )));
    }
}
