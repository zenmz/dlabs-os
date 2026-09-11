<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Commerce\Order\OrderService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/** `order:report-payment` — buyer melaporkan transfer manual sudah dilakukan. */
class OrderReportPaymentCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'order:report-payment
        {order-id}
        {transfer-reference}
        {amount-claimed}
        {--transfer-time= : unix timestamp, default sekarang}
        {--proof-blob-id=}
        {--role=buyer : role key yang di-unlock}';

    protected $description = 'Buyer: laporkan transfer manual sudah dilakukan';

    public function handle(OrderService $orders): int
    {
        $now = time();

        try {
            $key = $this->unlockRoleKey($this->option('role'), $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $record = $orders->reportPayment(
                orderId: $this->argument('order-id'),
                transferReference: $this->argument('transfer-reference'),
                transferTimeClaimed: $this->option('transfer-time') !== null ? (int) $this->option('transfer-time') : $now,
                amountClaimed: (int) $this->argument('amount-claimed'),
                proofBlobId: $this->option('proof-blob-id'),
                buyerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error("Gagal lapor pembayaran: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");

        return self::SUCCESS;
    }
}
