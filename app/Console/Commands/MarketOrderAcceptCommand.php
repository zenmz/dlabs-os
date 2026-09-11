<?php

namespace App\Console\Commands;

use App\Marketplace\Order\MarketplaceOrderService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:order:accept` — penjual menerima pesanan dengan **harga & ongkir final**.
 *
 * Keduanya diisi terpisah, bukan satu total: ongkir adalah hal yang paling sering
 * diperselisihkan, dan total gabungan membuat perselisihan itu tak bisa dibuktikan
 * dari objek bertanda tangan mana pun.
 */
class MarketOrderAcceptCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:order:accept
        {order-id}
        {item : harga barang (satuan minor, rupiah penuh)}
        {shipping : ongkir final (satuan minor)}
        {--currency=IDR}
        {--deadline-days=3 : batas waktu pembayaran}
        {--instructions= : instruksi bayar (rekening/QR) — dikirim PRIVAT, tak pernah broadcast}';

    protected $description = 'Penjual: terima pesanan barang fisik dengan harga + ongkir final';

    public function handle(MarketplaceOrderService $orders): int
    {
        $now = time();

        try {
            $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, $now);
        } catch (Throwable) {
            return self::FAILURE;
        }

        try {
            $record = $orders->accept(
                orderId: $this->argument('order-id'),
                itemMinor: (int) $this->argument('item'),
                shippingMinor: (int) $this->argument('shipping'),
                currency: (string) $this->option('currency'),
                paymentDeadline: $now + ((int) $this->option('deadline-days')) * 86400,
                paymentInstructions: (string) ($this->option('instructions') ?? ''),
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error('Gagal menerima pesanan: '.$e->getMessage());

            return self::FAILURE;
        }

        $total = $record->accepted_json['item_minor'] + $record->accepted_json['shipping_minor'];
        $this->info("Pesanan diterima. Total {$record->accepted_json['currency']} ".number_format($total, 0, ',', '.'));
        $this->line('Pembeli akan mengirim alamatnya setelah ini — barang baru bisa dikirim sesudah alamat masuk.');

        return self::SUCCESS;
    }
}
