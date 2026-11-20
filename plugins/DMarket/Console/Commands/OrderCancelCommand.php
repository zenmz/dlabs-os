<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Order\OrderService;
use Illuminate\Console\Command;
use Throwable;

/** `order:cancel` — buyer cancels an order (local transition + status notice to seller, no new signed wire object). */
class OrderCancelCommand extends Command
{
    protected $signature = 'order:cancel {order-id} {--reason=cancelled-by-buyer}';

    protected $description = 'Buyer: cancel order';

    public function handle(OrderService $orders): int
    {
        try {
            $record = $orders->cancel($this->argument('order-id'), $this->option('reason'), time());
        } catch (Throwable $e) {
            $this->error("Cancel order failed: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");

        return self::SUCCESS;
    }
}
