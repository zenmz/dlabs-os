<?php

namespace App\Marketplace\Reputation;

/**
 * Skor reputasi satu pihak **menurut jaringan node ini** — bukan angka otoritatif.
 * Dua node boleh melihat nilai berbeda untuk penjual yang sama, dan itu memang
 * desainnya (38-reputation-and-trust-graph.md §3).
 *
 * `full` = kesaksian dua-tanda-tangan (satu-satunya yang dihitung), `claims` =
 * kesaksian sepihak (ditampilkan, berbobot nol), `unanswered` = sepihak yang sudah
 * lewat masa tenggang tanpa ditanggapi.
 */
final readonly class ReputationScore
{
    public function __construct(
        public string $subjectEndpointId,
        public ?float $score,     // -1..1; null = belum ada kesaksian berbobot
        public int $full,
        public int $claims,
        public int $unanswered,
        public int $witnesses,
    ) {}

    public function hasScore(): bool
    {
        return $this->score !== null;
    }

    /**
     * Faktor pengali untuk peringkat pencarian. Penjual tanpa kesaksian TIDAK
     * dihukum (1.0): ketiadaan skor bukan tanda buruk, dan tampilan dilarang
     * memperlakukannya seperti peringatan (§6 dokumen reputasi).
     */
    public function rankFactor(): float
    {
        if ($this->score === null) {
            return 1.0;
        }

        return max(
            ReputationLimits::RANK_MIN_FACTOR,
            min(ReputationLimits::RANK_MAX_FACTOR, 1 + ReputationLimits::RANK_INFLUENCE * $this->score),
        );
    }

    /** Kalimat yang WAJIB menemani angka ini di mana pun ia ditampilkan. */
    public function caveat(): string
    {
        return 'Skor ini menurut jaringanmu sendiri, bukan penilaian global — dan reputasi BUKAN jaminan.';
    }
}
