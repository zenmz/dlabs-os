<?php

namespace App\Console\Commands;

use App\Marketplace\Order\MarketplaceOrderService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:order:received` — pembeli menyatakan barang diterima.
 *
 * Hanya pembeli yang boleh menjalankan ini; penjual tak punya jalur untuk menyatakan
 * barangnya sudah sampai (kalau punya, "selesai" jadi klaim sepihak pihak yang
 * paling diuntungkan).
 */
class MarketOrderReceivedCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:order:received {order-id} {--note= : catatan untuk penjual}';

    protected $description = 'Pembeli: konfirmasi barang sudah diterima';

    public function handle(MarketplaceOrderService $orders): int
    {
        $now = time();

        try {
            $key = $this->unlockRoleKey(KeyEnvelope::ROLE_BUYER, $now);
        } catch (Throwable) {
            return self::FAILURE;
        }

        try {
            $orders->confirmReceived($this->argument('order-id'), $this->option('note'), $key, $now);
        } catch (Throwable $e) {
            $this->error('Gagal mengonfirmasi penerimaan: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info('Penerimaan tercatat & diberitahukan ke penjual.');
        $this->line('Barang tak sesuai? Sengketa tetap bisa dibuka: php artisan market:order:dispute '.$this->argument('order-id').' tidak-sesuai');

        return self::SUCCESS;
    }
}
