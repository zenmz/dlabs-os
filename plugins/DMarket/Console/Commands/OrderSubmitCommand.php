<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Commerce\Order\BuyerReplyAddress;
use App\KeyVault\Console\UnlocksKey;
use App\Plugins\DMarket\Order\OrderService;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/** `order:submit` — buyer submits an OrderRequest; offer fields come from the verified catalog VendorOffer, buyer endpoint fields from this device. */
class OrderSubmitCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'order:submit
        {offer-id : offer_id of the verified VendorOffer chosen by the buyer}
        {buyer-endpoint-id : P2P endpoint_id of this buyer device}
        {buyer-encryption-pubkey : X25519 mailbox pubkey of this device}
        {--term-days= : required if offer kind=subscription}
        {--reply-valid-days=7}
        {--note=}
        {--role=buyer : role of the unlocked key}';

    protected $description = 'Buyer: submit a new OrderRequest via P2P mailbox (resolves offer_id to a verified VendorOffer)';

    public function handle(OrderService $orders): int
    {
        $termDays = $this->option('term-days');
        $now = time();

        try {
            $key = $this->unlockRoleKey($this->option('role'), $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        $replyAddress = new BuyerReplyAddress(
            endpointId: $this->argument('buyer-endpoint-id'),
            encryptionPubkey: $this->argument('buyer-encryption-pubkey'),
            validUntil: $now + ((int) $this->option('reply-valid-days')) * 86400,
        );

        try {
            $record = $orders->submit(
                offerId: $this->argument('offer-id'),
                requestedTermDays: $termDays !== null ? (int) $termDays : null,
                buyerReplyAddress: $replyAddress,
                buyerNote: $this->option('note'),
                buyerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error("Submit order failed: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("OrderRequest sent: order_id={$record->order_id}");

        return self::SUCCESS;
    }
}
