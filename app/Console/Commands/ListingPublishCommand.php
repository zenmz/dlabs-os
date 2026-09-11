<?php

namespace App\Console\Commands;

use App\Marketplace\Listing\ListingPublishService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Illuminate\Support\Str;
use Throwable;

/**
 * Terbitkan listing barang ke feed penjual node ini
 * (52-marketplace/00-listing-and-seller.md).
 *
 * Foto sengaja diterima sebagai HASH, bukan path: byte-nya ditarik peer lewat
 * blob P2P dan dicocokkan ke hash itu. Menerima path di sini akan mengaburkan
 * siapa yang bertanggung jawab menyediakan byte-nya.
 */
class ListingPublishCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'listing:publish
        {title : judul barang}
        {amount : harga dalam satuan minor (rupiah penuh, tanpa desimal)}
        {--listing-id= : pakai id yang sudah ada untuk menerbitkan VERSI BARU (harga/stok berubah)}
        {--description= : deskripsi}
        {--category=lainnya : kategori}
        {--currency=IDR : mata uang}
        {--region=* : wilayah kirim, boleh berulang}
        {--shipping-note= : catatan ongkir (angka final dinego saat order)}
        {--media=* : sha256:size:mime foto yang sudah ada di blob store, boleh berulang}
        {--stock=available : available|limited|out}';

    protected $description = 'Terbitkan listing barang ke feed penjual node ini';

    public function handle(ListingPublishService $publisher): int
    {
        $media = [];
        foreach ((array) $this->option('media') as $spec) {
            $parts = explode(':', (string) $spec);
            if (count($parts) !== 3) {
                $this->error("Format --media salah: {$spec} (harus sha256:size:mime).");

                return self::FAILURE;
            }
            $media[] = ['blob_sha256' => $parts[0], 'size' => (int) $parts[1], 'mime' => $parts[2]];
        }

        try {
            $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, time());
        } catch (Throwable) {
            return self::FAILURE;
        }

        try {
            $listing = $publisher->publish(
                listingId: (string) ($this->option('listing-id') ?: Str::uuid()),
                title: (string) $this->argument('title'),
                description: (string) ($this->option('description') ?? ''),
                category: (string) $this->option('category'),
                currency: (string) $this->option('currency'),
                amountMinor: (int) $this->argument('amount'),
                shippingRegions: array_values((array) $this->option('region')),
                shippingNote: $this->option('shipping-note'),
                media: $media,
                stockHint: (string) $this->option('stock'),
                merchantKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Listing terbit: {$listing->listingId} v{$listing->listingVersion}");
        $this->line("content_hash : {$listing->contentHash()}");
        $this->line("feed penjual : {$listing->sellerEndpointId}");
        $this->line('Pembeli baru bisa melihatnya setelah mengikuti penjual ini: php artisan merchant:follow '.$listing->sellerEndpointId);

        return self::SUCCESS;
    }
}
