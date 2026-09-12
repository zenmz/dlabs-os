<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Order\OrderService;
use Illuminate\Console\Command;
use Throwable;

/** `order:cancel` — buyer membatalkan order (transisi lokal + notifikasi status ke seller, tanpa wire object signed baru). */
class OrderCancelCommand extends Command
{
    protected $signature = 'order:cancel {order-id} {--reason=cancelled-by-buyer}';

    protected $description = 'Buyer: batalkan order';

    public function handle(OrderService $orders): int
    {
        try {
            $record = $orders->cancel($this->argument('order-id'), $this->option('reason'), time());
        } catch (Throwable $e) {
            $this->error("Gagal cancel order: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");

        return self::SUCCESS;
    }
}
