<?php

namespace App\Console\Commands;

use App\Marketplace\Order\DisputeNote;
use App\Marketplace\Order\MarketplaceOrderService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:order:dispute` — buka atau tanggapi sengketa.
 *
 * Yang TIDAK dilakukan perintah ini, dan tak akan pernah: menahan dana (tak ada dana
 * yang lewat sistem ini), membatalkan pesanan, atau menentukan siapa yang benar.
 * Sengketa yang tak disepakati **tetap terbuka** — dan justru itulah sinyalnya
 * (52-marketplace/10-fulfillment-and-disputes.md §4).
 */
class MarketOrderDisputeCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:order:dispute
        {order-id}
        {reason : tidak-sampai|tidak-sesuai|rusak|lainnya}
        {--as=buyer : peranmu di pesanan ini (buyer|seller)}
        {--respond : tanggapi sengketa yang sudah terbuka, bukan membuka baru}
        {--note= : keterangan (dikirim privat; objek sengketa hanya membawa hash-nya)}';

    protected $description = 'Buka atau tanggapi sengketa pesanan barang fisik';

    public function handle(MarketplaceOrderService $orders): int
    {
        $now = time();
        $role = (string) $this->option('as');

        if (! in_array($role, ['buyer', 'seller'], true)) {
            $this->error('--as hanya boleh buyer atau seller.');

            return self::FAILURE;
        }

        try {
            $key = $this->unlockRoleKey($role === 'buyer' ? KeyEnvelope::ROLE_BUYER : KeyEnvelope::ROLE_MERCHANT, $now);
        } catch (Throwable) {
            return self::FAILURE;
        }

        $orderId = $this->argument('order-id');
        $reason = (string) $this->argument('reason');
        $note = $this->option('note');

        try {
            $this->option('respond')
                ? $orders->respondToDispute($orderId, $role, $reason, $note, $key, $now)
                : $orders->openDispute($orderId, $role, $reason, $note, $key, $now);
        } catch (Throwable $e) {
            $this->error('Gagal mencatat sengketa: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info('Catatan sengketa tersimpan & terkirim ke lawan transaksi.');
        $this->warn('Sengketa DICATAT, bukan diputus. Tak ada dana yang ditahan, tak ada pembatalan, dan tak ada pihak yang dimenangkan sistem.');
        $this->line('Alasan yang dikenal: '.implode(', ', DisputeNote::KNOWN_REASONS));

        return self::SUCCESS;
    }
}
