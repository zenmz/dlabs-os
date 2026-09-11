<?php

namespace App\Marketplace\Reputation;

/**
 * Parameter reputasi. Semuanya **default v1** — dokumen sengaja menolak mengunci
 * fungsi peluruhan/bobot sebelum ada data jaringan nyata
 * (38-reputation-and-trust-graph.md §7), jadi angka di sini boleh berubah tanpa
 * mengubah desainnya.
 */
final class ReputationLimits
{
    public const int RATING_MIN = 1;

    public const int RATING_MAX = 5;

    /**
     * Masa tenggang sebelum receipt sepihak ditandai "lawan tak menanggapi".
     * Penanda TAMPILAN, bukan hukuman — skor siapa pun tak turun karenanya.
     */
    public const int COUNTERSIGN_GRACE_SECS = 14 * 24 * 60 * 60;

    /** Bobot jarak sosial penyaksi (38-...md §3). */
    public const float WEIGHT_TRUSTED_CONTACT = 1.0;

    public const float WEIGHT_KNOWN_CONTACT = 0.5;

    public const float WEIGHT_FOLLOWED_MERCHANT = 0.5;

    /**
     * Penyaksi yang tak terhubung ke trust graph-ku. Hampir nol, bukan nol — orang
     * asing tak dianggap tak ada sama sekali.
     */
    public const float WEIGHT_STRANGER = 0.05;

    /**
     * **Batas TOTAL sumbangan seluruh orang asing**, bukan per-orang.
     *
     * Bobot kecil per-penyaksi saja TIDAK cukup dan itu terbukti di uji sybil:
     * 1.000 identitas × 0,05 = bobot 50, mengalahkan satu kontak tepercaya (1,0)
     * dua puluh kali lipat — persis serangan yang mau dicegah. Karena identitas P2P
     * gratis dibuat, satu-satunya pertahanan yang benar-benar bekerja adalah
     * membatasi apa yang bisa dicapai SELURUH orang asing bersama-sama: di sini
     * setengah suara satu kontak tepercaya, berapa pun jumlah mereka.
     */
    public const float STRANGER_TOTAL_CAP = 0.5;

    /** Receipt penuh-bobot pertama dari satu penyaksi; sisanya diredam. */
    public const int SATURATION_AFTER = 3;

    public const float SATURATION_FACTOR = 0.25;

    /** Pengaruh reputasi pada peringkat pencarian (M2) — sengaja lembut. */
    public const float RANK_INFLUENCE = 0.3;

    public const float RANK_MIN_FACTOR = 0.4;

    public const float RANK_MAX_FACTOR = 1.6;
}
