<?php

namespace App\Console\Commands;

use App\Marketplace\Search\SearchService;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\MerchantSubscriptions;
use Illuminate\Console\Command;
use Throwable;

/**
 * Ikuti / berhenti mengikuti penjual — sekaligus gerbang apa yang boleh masuk
 * store node ini (52-marketplace/00-listing-and-seller.md §"Kendali spam").
 *
 * Tanpa mengikuti, listing penjual itu tak pernah disimpan walau frame-nya sampai:
 * di jaringan tanpa gerbang penerbitan, satu-satunya kendali ada di sisi penerima.
 */
class MerchantFollowCommand extends Command
{
    protected $signature = 'merchant:follow
        {endpoint-id? : endpoint_id penjual; kosong = tampilkan daftar yang diikuti}
        {--note= : catatan lokal (tak pernah disebar)}
        {--unfollow : berhenti mengikuti}
        {--forget : saat unfollow, buang juga cache listing penjual itu}
        {--resubscribe : pastikan seluruh langganan aktif lagi di daemon (mis. sesudah daemon restart)}';

    protected $description = 'Kelola penjual marketplace yang diikuti node ini';

    public function handle(MerchantSubscriptions $subscriptions, ListingStore $listings, SearchService $search): int
    {
        if ($this->option('resubscribe')) {
            try {
                $count = $subscriptions->resubscribeAll();
            } catch (Throwable $e) {
                $this->error($e->getMessage());

                return self::FAILURE;
            }

            $this->info("{$count} langganan feed penjual dipastikan aktif.");

            return self::SUCCESS;
        }

        $endpointId = $this->argument('endpoint-id');

        if ($endpointId === null) {
            return $this->tampilkanDaftar($subscriptions);
        }

        if ($this->option('unfollow')) {
            $subscriptions->unfollow($endpointId);
            $this->info("Berhenti mengikuti {$endpointId}.");

            if ($this->option('forget')) {
                $dibuang = $listings->forgetSeller($endpointId);
                $this->line("{$dibuang} baris listing dibuang dari cache lokal (objeknya tetap hidup di penerbitnya).");
            }

            return self::SUCCESS;
        }

        try {
            $subscriptions->follow($endpointId, $this->option('note'), time());
        } catch (Throwable $e) {
            $this->error('Gagal berlangganan feed penjual: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info("Mengikuti {$endpointId} — listing penjual ini sekarang diterima.");
        $this->line('Feed: '.$subscriptions->feedIdFor($endpointId));

        // Barang yang tadi muncul di hasil pencarian sudah sah & ada di tangan;
        // tanpa promosi ini pemakai harus menunggu penjualnya menerbitkan versi baru
        // sebelum barangnya muncul di store.
        $dipromosikan = $search->promoteResultsFor($endpointId, time());
        if ($dipromosikan > 0) {
            $this->line("{$dipromosikan} listing dari hasil pencarian dipindahkan ke store lokal.");
        }

        return self::SUCCESS;
    }

    private function tampilkanDaftar(MerchantSubscriptions $subscriptions): int
    {
        $following = $subscriptions->following();

        if ($following === []) {
            $this->line('Belum mengikuti penjual mana pun.');

            return self::SUCCESS;
        }

        foreach ($following as $endpointId) {
            $this->line("· {$endpointId}");
        }

        return self::SUCCESS;
    }
}
