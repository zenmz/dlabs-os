<?php

namespace App\Marketplace\Search;

/**
 * Pencarian fan-out memakai **mailbox** kernel, bukan feed
 * (32-market-catalog-and-discovery.md §"Search fan-out").
 *
 * Alasannya: query itu 1:1 dan berumur pendek — menaruhnya di feed berarti setiap
 * pencarian jadi objek yang di-gossip dan disimpan peer selamanya, persis biaya
 * yang dihindari saat memutuskan feed per-penjual.
 */
final class SearchTopic
{
    public const string APP = 'dmarket-search';

    public const string MSG_QUERY = 'search-query';

    public const string MSG_ANSWER = 'search-answer';

    /**
     * Kernel men-dedupe mailbox per `(app, id)` di sisi penerima. Query memakai id
     * yang sama di tiap hop **dengan sengaja**: peer yang sudah menerima query ini
     * dari jalur lain akan menolak salinan keduanya di tingkat kernel, sebelum satu
     * baris PHP pun berjalan.
     */
    public static function queryMessageId(string $queryId): string
    {
        return $queryId.':q';
    }

    /**
     * Jawaban sebaliknya WAJIB unik per penjawab — kalau tidak, jawaban dari peer
     * kedua akan terbuang sebagai "duplikat" oleh dedupe kernel. Yang dipakai adalah
     * endpoint penjawab ASLI (bukan perelay), supaya satu jawaban yang sampai lewat
     * dua jalur tetap dianggap satu.
     */
    public static function answerMessageId(string $queryId, string $answeredBy): string
    {
        return $queryId.':a:'.$answeredBy;
    }
}
