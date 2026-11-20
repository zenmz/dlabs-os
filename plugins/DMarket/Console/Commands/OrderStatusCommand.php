<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Commerce\Order\Models\OrderRecord;
use Illuminate\Console\Command;

/** `order:status` — read the local order record (buyer or seller, depending on the machine). */
class OrderStatusCommand extends Command
{
    protected $signature = 'order:status {order-id} {--role= : buyer|seller, leave empty to take any matching row}';

    protected $description = 'Read local order status';

    public function handle(): int
    {
        $query = OrderRecord::query()->where('order_id', $this->argument('order-id'));
        if ($this->option('role') !== null) {
            $query->where('role', $this->option('role'));
        }
        $record = $query->first();

        if ($record === null) {
            $this->error("Order {$this->argument('order-id')} not found in local records.");

            return self::FAILURE;
        }

        $this->line("order_id: {$record->order_id}");
        $this->line("role: {$record->role}");
        $this->line("status: {$record->status}");
        $this->line('license_id: '.($record->license_id ?? '-'));
        $this->line('license_event_hash: '.($record->license_event_hash ?? '-'));
        $this->line('reason_code: '.($record->reason_code ?? '-'));

        return self::SUCCESS;
    }
}
