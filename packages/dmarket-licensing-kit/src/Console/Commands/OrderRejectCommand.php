<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Commerce\Order\OrderService;
use Illuminate\Console\Command;
use Throwable;

/** `order:reject` — seller menolak order (transisi lokal + notifikasi status ke buyer, tanpa wire object signed baru). */
class OrderRejectCommand extends Command
{
    protected $signature = 'order:reject {order-id} {--reason=rejected-by-seller}';

    protected $description = 'Seller: tolak order';

    public function handle(OrderService $orders): int
    {
        try {
            $record = $orders->reject($this->argument('order-id'), $this->option('reason'), time());
        } catch (Throwable $e) {
            $this->error("Gagal reject order: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");

        return self::SUCCESS;
    }
}
