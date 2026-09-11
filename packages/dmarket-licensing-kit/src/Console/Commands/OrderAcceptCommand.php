<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Commerce\Order\OrderService;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/** `order:accept` — seller (fixture, operator role) menerima order + kirim instruksi pembayaran. */
class OrderAcceptCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'order:accept
        {order-id}
        {amount-minor}
        {currency}
        {payment-instructions}
        {--deadline-days=3}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : cert_id pemegang key penandatangan (envelope-nya per-cert di vault)}';

    protected $description = 'Seller: terima OrderRequest + kirim instruksi pembayaran';

    public function handle(OrderService $orders): int
    {
        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $this->option('cert-id'), CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $record = $orders->accept(
                orderId: $this->argument('order-id'),
                amountMinor: (int) $this->argument('amount-minor'),
                currency: $this->argument('currency'),
                paymentDeadline: $now + ((int) $this->option('deadline-days')) * 86400,
                paymentInstructions: $this->argument('payment-instructions'),
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error("Gagal accept order: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");

        return self::SUCCESS;
    }
}
