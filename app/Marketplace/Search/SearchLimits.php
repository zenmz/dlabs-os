<?php

namespace App\Marketplace\Search;

/**
 * Batas pencarian fan-out. Ini bukan tuning performa — tanpa batas, satu query
 * membanjiri jaringan (amplification) dan satu jawaban membanjiri store penerima
 * (32-market-catalog-and-discovery.md §"Search fan-out").
 *
 * Angkanya default v1 dan boleh diubah; yang TIDAK boleh hilang adalah keberadaan
 * batasnya sendiri.
 */
final class SearchLimits
{
    /** Hop maksimum. 2 = kontakku + kontak mereka; lebih dari itu biayanya meledak. */
    public const int MAX_TTL = 2;

    /** Peer yang dikirimi satu query per hop. */
    public const int MAX_FANOUT = 8;

    /** Listing per satu pesan jawaban. */
    public const int MAX_LISTINGS_PER_ANSWER = 20;

    /** Jawaban yang diproses per query — sisanya dibuang tanpa diverifikasi. */
    public const int MAX_ANSWERS_PER_QUERY = 32;

    /** Hasil yang disimpan per query. */
    public const int MAX_RESULTS_PER_QUERY = 200;

    /** Umur query: jawaban yang datang setelah ini dianggap tak diminta. */
    public const int QUERY_WINDOW_SECS = 90;

    public const int MAX_TERMS_LEN = 100;

    /**
     * Query masuk yang dilayani per pengirim per menit. Ini pertahanan amplifikasi:
     * tanpanya satu peminta bisa memaksa node ini menyalakan MAX_FANOUT dial untuk
     * tiap pesan yang ia kirim.
     */
    public const int INBOUND_QUERIES_PER_SENDER = 20;

    public const int INBOUND_WINDOW_SECS = 60;
}
