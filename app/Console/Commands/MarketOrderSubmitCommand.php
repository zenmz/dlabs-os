<?php

namespace App\Console\Commands;

use App\Commerce\Order\BuyerReplyAddress;
use App\Marketplace\Order\MarketplaceOrderService;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:order:submit` — pesan barang fisik dari listing yang tersimpan di node ini
 * (52-marketplace/10-fulfillment-and-disputes.md).
 *
 * Beda dari `order:submit` vertikal lisensi: sumbernya `Listing` self-signed, bukan
 * `VendorOffer` bercert — jadi tak ada rantai ke root DLabs yang bisa dicek, dan
 * peringatan risiko di bawah bukan basa-basi.
 */
class MarketOrderSubmitCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:order:submit
        {listing-id : listing_id barang yang dipesan}
        {--qty=1 : jumlah}
        {--region= : wilayah kirim kasar (BUKAN alamat); default dari wilayah pertama listing}
        {--note= : catatan untuk penjual}
        {--reply-valid-days=14}';

    protected $description = 'Pembeli: pesan barang fisik dari listing yang tersimpan';

    public function handle(MarketplaceOrderService $orders, P2pService $p2p): int
    {
        $now = time();

        try {
            $key = $this->unlockRoleKey(KeyEnvelope::ROLE_BUYER, $now);
        } catch (Throwable) {
            return self::FAILURE;
        }

        try {
            $replyAddress = new BuyerReplyAddress(
                endpointId: $p2p->endpointId(),
                encryptionPubkey: (string) (collect($p2p->listContacts())->firstWhere('endpoint_id', $p2p->endpointId())['enc_pubkey'] ?? ''),
                validUntil: $now + ((int) $this->option('reply-valid-days')) * 86400,
            );

            $record = $orders->submitFromListing(
                listingId: $this->argument('listing-id'),
                quantity: (int) $this->option('qty'),
                shippingRegion: (string) ($this->option('region') ?? ''),
                buyerReplyAddress: $replyAddress,
                buyerNote: $this->option('note'),
                buyerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error('Gagal memesan: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info("Pesanan terkirim: order_id={$record->order_id}");
        $this->line('Tunggu penjual menerima (harga + ongkir final), baru kirim alamat: php artisan market:order:contact '.$record->order_id);
        $this->warn('Barang ini dijual peer lain tanpa jaminan siapa pun. Pihak yang membayar lebih dulu menanggung risiko penuh.');

        return self::SUCCESS;
    }
}
