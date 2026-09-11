<?php

namespace App\Console\Commands;

use App\Marketplace\Listing\Listing;
use App\Marketplace\Store\ListingStore;
use Illuminate\Console\Command;

/**
 * Listing aktif yang tersimpan di node ini — yaitu milik penjual yang diikuti.
 * Bukan "seluruh barang yang ada di jaringan": penemuan penjual baru lewat
 * pencarian fan-out (M2) dan hasilnya memang tak pernah lengkap
 * (02-ecosystem-concept.md §5).
 */
class ListingListCommand extends Command
{
    protected $signature = 'listing:list {--seller= : batasi ke satu endpoint penjual}';

    protected $description = 'Tampilkan listing aktif yang tersimpan di node ini';

    public function handle(ListingStore $store): int
    {
        $seller = $this->option('seller');
        $listings = $seller ? $store->bySeller($seller) : $store->active();

        if ($listings === []) {
            $this->line($seller
                ? "Tak ada listing aktif dari {$seller} (sudah mengikuti penjualnya?)."
                : 'Belum ada listing tersimpan — ikuti penjual dulu: php artisan merchant:follow <endpoint>');

            return self::SUCCESS;
        }

        $this->table(
            ['LISTING', 'V', 'JUDUL', 'HARGA', 'STOK', 'PENJUAL'],
            array_map(fn (Listing $l) => [
                substr($l->listingId, 0, 8),
                $l->listingVersion,
                mb_strimwidth($l->title, 0, 40, '…'),
                $l->currency.' '.number_format($l->amountMinor, 0, ',', '.'),
                $l->stockHint,
                substr($l->sellerEndpointId, 0, 12).'…',
            ], $listings),
        );

        $this->line(count($listings).' listing aktif — hanya dari penjual yang kamu ikuti, bukan daftar lengkap jaringan.');

        return self::SUCCESS;
    }
}
