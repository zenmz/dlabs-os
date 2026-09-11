<?php

namespace App\Marketplace\Search;

use App\Marketplace\Listing\Listing;
use Throwable;

/**
 * Amplop wire pencarian. Pola sama `ListingWireCodec`: `kind` eksplisit, dan payload
 * rusak menghasilkan `null` — pemanggil mengabaikannya diam-diam, karena satu frame
 * jelek dari peer mana pun tak boleh menjatuhkan jalur SSE.
 */
final class SearchWireCodec
{
    public const string KIND_QUERY = 'search-query';

    public const string KIND_ANSWER = 'search-answer';

    public static function encodeQuery(SearchQuery $query): array
    {
        return ['kind' => self::KIND_QUERY, 'query' => $query->toArray()];
    }

    public static function decodeQuery(array $envelope): ?SearchQuery
    {
        if (($envelope['kind'] ?? null) !== self::KIND_QUERY || ! is_array($envelope['query'] ?? null)) {
            return null;
        }

        try {
            return SearchQuery::fromArray($envelope['query']);
        } catch (Throwable) {
            return null;
        }
    }

    public static function encodeAnswer(SearchAnswer $answer): array
    {
        return ['kind' => self::KIND_ANSWER, 'answer' => $answer->toArray()];
    }

    /**
     * Entri listing yang bentuknya rusak dibuang di sini; yang tanda tangannya palsu
     * TIDAK — itu urusan `ListingVerifier` di `SearchService`, supaya penolakan
     * kriptografis punya satu rumah saja.
     */
    public static function decodeAnswer(array $envelope): ?SearchAnswer
    {
        if (($envelope['kind'] ?? null) !== self::KIND_ANSWER || ! is_array($envelope['answer'] ?? null)) {
            return null;
        }

        $answer = $envelope['answer'];
        if (! isset($answer['query_id'], $answer['answered_by']) || ! is_array($answer['listings'] ?? null)) {
            return null;
        }

        $listings = [];
        foreach ($answer['listings'] as $raw) {
            if (! is_array($raw)) {
                continue;
            }

            try {
                $listings[] = Listing::fromArray($raw);
            } catch (Throwable) {
                // entri tak lengkap — buang entrinya, jangan buang seluruh jawaban
            }
        }

        return new SearchAnswer(
            queryId: (string) $answer['query_id'],
            listings: $listings,
            answeredBy: (string) $answer['answered_by'],
            hop: (int) ($answer['hop'] ?? 0),
        );
    }
}
