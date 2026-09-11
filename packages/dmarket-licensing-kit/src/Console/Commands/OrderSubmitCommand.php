<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\OrderService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/**
 * `order:submit` — buyer mengajukan OrderRequest baru berdasar `offer_id`
 * (35-order-protocol.md). `OrderService::submit()` me-resolve offer_id ke
 * `VendorOffer` TERVERIFIKASI dari MarketStore (slice 6A) — offer_hash,
 * product_id, kind, seller_endpoint_id, accepted_terms_hash SEMUA diisi
 * dari objek katalog itu, bukan diketik manual lagi.
 * `buyer-endpoint-id`/`buyer-encryption-pubkey` tetap diisi manual dari
 * identitas P2P device ini sendiri (`GET {daemon}/identity` + config mailbox).
 */
class OrderSubmitCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'order:submit
        {offer-id : offer_id VendorOffer terverifikasi yang dipilih buyer}
        {buyer-endpoint-id : endpoint_id P2P device buyer ini}
        {buyer-encryption-pubkey : X25519 pubkey mailbox device ini}
        {--term-days= : wajib kalau offer kind=subscription}
        {--reply-valid-days=7}
        {--note=}
        {--role=buyer : role key yang di-unlock}';

    protected $description = 'Buyer: ajukan OrderRequest baru via mailbox P2P (resolve offer_id ke VendorOffer terverifikasi)';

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
            $this->error("Gagal submit order: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("OrderRequest terkirim: order_id={$record->order_id}");

        return self::SUCCESS;
    }
}
