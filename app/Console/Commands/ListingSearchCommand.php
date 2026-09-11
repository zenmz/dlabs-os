<?php

namespace App\Console\Commands;

use App\Marketplace\Search\RankedResult;
use App\Marketplace\Search\SearchLimits;
use App\Marketplace\Search\SearchRanker;
use App\Marketplace\Search\SearchService;
use App\Marketplace\Store\SearchResultStore;
use Illuminate\Console\Command;
use Throwable;

/**
 * Cari barang ke peer tersambung (M2). Jawabannya masuk lewat `p2p:listen` (SSE),
 * jadi command ini mengirim query lalu menunggu tabel hasil terisi — bukan menunggu
 * balasan HTTP.
 *
 * Dua peringatan di bawah WAJIB tetap tercetak: hasil pencarian P2P tak pernah
 * lengkap, dan kata kunci bocor ke tiap peer yang dilewatinya
 * (32-market-catalog-and-discovery.md §"Search fan-out").
 */
class ListingSearchCommand extends Command
{
    protected $signature = 'listing:search
        {terms : kata kunci (semua kata harus cocok)}
        {--category= : batasi ke satu kategori}
        {--wait=10 : detik menunggu jawaban masuk}';

    protected $description = 'Cari barang ke peer tersambung lewat pencarian fan-out P2P';

    public function handle(SearchService $search, SearchResultStore $results, SearchRanker $ranker): int
    {
        $terms = (string) $this->argument('terms');

        try {
            $dispatch = $search->search($terms, $this->option('category'), time());
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        if ($dispatch->peers === []) {
            $this->warn('Tak ada peer tersambung yang bisa ditanya — pencarian tak terkirim ke mana pun.');
            $this->line('Query id: '.$dispatch->queryId);

            return self::SUCCESS;
        }

        $this->line('Query '.substr($dispatch->queryId, 0, 8).' terkirim ke '.count($dispatch->peers).' peer (TTL '.SearchLimits::MAX_TTL.').');

        $wait = max(0, (int) $this->option('wait'));
        if ($wait > 0) {
            $this->tunggu($dispatch->queryId, $wait);
        }

        $this->tampilkan($ranker->rank($results->forQuery($dispatch->queryId), $terms), $dispatch->queryId);

        return self::SUCCESS;
    }

    private function tunggu(string $queryId, int $wait): void
    {
        $bar = $this->output->createProgressBar($wait);
        $bar->start();

        for ($i = 0; $i < $wait; $i++) {
            sleep(1);
            $bar->advance();
        }

        $bar->finish();
        $this->newLine(2);
    }

    /** @param  RankedResult[]  $ranked */
    private function tampilkan(array $ranked, string $queryId): void
    {
        if ($ranked === []) {
            $this->line('Belum ada jawaban. Coba `php artisan listing:search:results '.substr($queryId, 0, 8).'…` sebentar lagi —');
            $this->line('jawaban bisa datang setelah command ini selesai, selama `p2p:listen` jalan.');
            $this->peringatan();

            return;
        }

        $this->table(
            ['SKOR', 'JUDUL', 'HARGA', 'STOK', 'PENJUAL', 'KENAPA'],
            array_map(fn (RankedResult $r) => [
                number_format($r->score, 2),
                mb_strimwidth($r->listing->title, 0, 36, '…'),
                $r->listing->currency.' '.number_format($r->listing->amountMinor, 0, ',', '.'),
                $r->listing->stockHint,
                substr($r->listing->sellerEndpointId, 0, 12).'…',
                $r->reason,
            ], $ranked),
        );

        $this->line('Ikuti penjualnya supaya barangnya tersimpan: php artisan merchant:follow <endpoint>');
        $this->line('Query id penuh: '.$queryId);
        $this->peringatan();
    }

    private function peringatan(): void
    {
        $this->newLine();
        $this->warn('Hasil pencarian P2P TIDAK PERNAH LENGKAP — ia hanya mencakup peer yang tersambung saat ini dan mau menjawab.');
        $this->warn('Kata kunci pencarianmu terbaca oleh tiap peer yang dilewatinya. Pencarian ini tidak privat.');
        // Skor lokal, bukan fakta — node lain bisa melihat urutan berbeda untuk
        // penjual yang sama (38-reputation-and-trust-graph.md §3).
        $this->line('Skor dihitung menurut jaringanmu sendiri, bukan penilaian global.');
    }
}
