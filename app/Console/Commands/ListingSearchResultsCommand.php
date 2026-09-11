<?php

namespace App\Console\Commands;

use App\Marketplace\Search\RankedResult;
use App\Marketplace\Search\SearchRanker;
use App\Marketplace\Store\Models\SearchQueryRecord;
use App\Marketplace\Store\SearchResultStore;
use Illuminate\Console\Command;

/**
 * Baca hasil pencarian yang sudah masuk — jawaban datang asinkron lewat
 * `p2p:listen`, jadi seringkali baru lengkap setelah `listing:search` selesai.
 *
 * Hasilnya FANA: query kedaluwarsa (beserta hasilnya) dibuang saat pencarian
 * berikutnya. Ini bukan riwayat belanja.
 */
class ListingSearchResultsCommand extends Command
{
    protected $signature = 'listing:search:results
        {query-id? : id query (boleh awalannya saja); kosong = query terakhir milik node ini}';

    protected $description = 'Tampilkan hasil pencarian marketplace yang sudah diterima';

    public function handle(SearchResultStore $results, SearchRanker $ranker): int
    {
        $record = $this->cariQuery($this->argument('query-id'));

        if ($record === null) {
            $this->line('Query tak ditemukan (mungkin sudah kedaluwarsa). Mulai pencarian baru: php artisan listing:search "<kata kunci>"');

            return self::SUCCESS;
        }

        $ranked = $ranker->rank($results->forQuery($record->query_id), (string) $record->terms);

        if ($ranked === []) {
            $this->line('Belum ada jawaban untuk "'.$record->terms.'".');

            return self::SUCCESS;
        }

        $this->table(
            ['SKOR', 'JUDUL', 'HARGA', 'PENJUAL', 'KENAPA'],
            array_map(fn (RankedResult $r) => [
                number_format($r->score, 2),
                mb_strimwidth($r->listing->title, 0, 36, '…'),
                $r->listing->currency.' '.number_format($r->listing->amountMinor, 0, ',', '.'),
                substr($r->listing->sellerEndpointId, 0, 12).'…',
                $r->reason,
            ], $ranked),
        );

        $this->warn('Hasil pencarian P2P TIDAK PERNAH LENGKAP — hanya peer yang tersambung & mau menjawab yang terwakili di sini.');

        return self::SUCCESS;
    }

    private function cariQuery(?string $queryId): ?SearchQueryRecord
    {
        if ($queryId === null) {
            return SearchQueryRecord::query()->whereNull('origin')->orderByDesc('received_at')->first();
        }

        return SearchQueryRecord::query()->whereKey($queryId)->first()
            ?? SearchQueryRecord::query()->where('query_id', 'like', $queryId.'%')->whereNull('origin')->first();
    }
}
