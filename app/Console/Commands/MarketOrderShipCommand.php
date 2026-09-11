<?php

namespace App\Console\Commands;

use App\Marketplace\Order\MarketplaceOrderService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:order:ship` — penjual menyatakan barang dikirim.
 *
 * Resi **opsional**: mewajibkannya akan mengecualikan antar-sendiri dan COD, justru
 * transaksi lingkaran-kenal yang paling cocok untuk marketplace ini.
 */
class MarketOrderShipCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:order:ship
        {order-id}
        {--carrier= : kurir (opsional)}
        {--tracking= : nomor resi (opsional)}
        {--eta-days= : perkiraan hari sampai (opsional)}';

    protected $description = 'Penjual: tandai barang sudah dikirim';

    public function handle(MarketplaceOrderService $orders): int
    {
        $now = time();

        try {
            $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, $now);
        } catch (Throwable) {
            return self::FAILURE;
        }

        $etaDays = $this->option('eta-days');

        try {
            $orders->ship(
                orderId: $this->argument('order-id'),
                carrier: $this->option('carrier'),
                trackingRef: $this->option('tracking'),
                etaAt: $etaDays === null ? null : $now + ((int) $etaDays) * 86400,
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error('Gagal menandai pengiriman: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info('Pengiriman tercatat & diberitahukan ke pembeli.');
        $this->line('Hanya PEMBELI yang bisa menyatakan barang diterima — itu bukan tombol yang kamu punya.');

        return self::SUCCESS;
    }
}
