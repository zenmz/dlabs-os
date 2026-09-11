<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Commerce\Order\OrderService;
use Illuminate\Console\Command;
use Throwable;

/**
 * `order:expire` — seller menutup order `accepted` yang tenggat bayarnya sudah
 * lewat (transisi lokal + notice status ke buyer, tanpa wire object signed baru).
 *
 * Dijalankan operator, BUKAN cron: ketiadaan auto-expire itu keputusan sadar,
 * lihat docblock `OrderStatus::Expired` dan `OrderService::expire()`.
 */
class OrderExpireCommand extends Command
{
    protected $signature = 'order:expire {order-id} {--reason=payment-deadline-passed}';

    protected $description = 'Seller: tandai order hangus (tenggat bayar lewat)';

    public function handle(OrderService $orders): int
    {
        try {
            $record = $orders->expire($this->argument('order-id'), $this->option('reason'), time());
        } catch (Throwable $e) {
            $this->error("Gagal menghanguskan order: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");

        return self::SUCCESS;
    }
}
