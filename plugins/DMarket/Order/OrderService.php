<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderMessenger;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderTopic;
use App\Commerce\Order\OrderVertical;
use App\Commerce\SigningKey;
use App\Licensing\DomainSeparation;
use App\Licensing\License\LicensePayload;
use App\Plugins\DMarket\Catalog\MarketStore;
use Illuminate\Support\Str;
use RuntimeException;

/**
 * Shared order protocol for both sides (`role` column) and both verticals. Deliberately license-agnostic: the end of
 * the transaction belongs to vertical services (`LicenseOrderApproval`). `submit()` resolves the offer from the verified `MarketStore`.
 */
final class OrderService
{
    // wide enough for a nervous double click, far narrower than a genuine second purchase
    private const int DOUBLE_SUBMIT_WINDOW_SECONDS = 30;

    public function __construct(
        private readonly OrderMessenger $messenger,
        private readonly MarketStore $market,
    ) {}

    /** @throws RuntimeException offer_id not found or unverified, unknown product, or mismatched term_days. */
    public function submit(
        string $offerId,
        ?int $requestedTermDays,
        BuyerReplyAddress $buyerReplyAddress,
        ?string $buyerNote,
        SigningKey $buyerKey,
        int $now,
        OrderVertical $vertical = OrderVertical::License,
    ): OrderRecord {
        $offer = $this->market->verifiedOfferById($offerId);
        if ($offer === null) {
            throw new RuntimeException("Offer \"{$offerId}\" not found or not yet verified in MarketStore.");
        }
        if (! $offer->isValidAt($now)) {
            throw new RuntimeException("Offer \"{$offerId}\" is not valid now (expired or not yet started).");
        }

        $product = $this->market->verifiedProduct($offer->productId);
        if ($product === null) {
            throw new RuntimeException("ProductDefinition \"{$offer->productId}\" not found or not verified in MarketStore.");
        }

        if ($offer->kind === LicensePayload::KIND_SUBSCRIPTION) {
            if ($requestedTermDays === null) {
                throw new RuntimeException('requestedTermDays is required for offers of kind=subscription.');
            }
            if ($offer->termDays !== null && $requestedTermDays !== $offer->termDays) {
                throw new RuntimeException("requestedTermDays ({$requestedTermDays}) does not match the offer term_days ({$offer->termDays}).");
            }
            if (! $product->allowsTermDays($requestedTermDays)) {
                throw new RuntimeException('requestedTermDays is not in the ProductDefinition allowed_terms_days.');
            }
        } else {
            $requestedTermDays = null;
        }

        $this->messenger->assertKnownContact($offer->sellerEndpointId);

        // time window, not a permanent ban: ordering the same offer twice is legal, twice within seconds is not
        $duplicate = OrderRecord::query()
            ->where('role', 'buyer')
            ->where('status', OrderStatus::Submitted->value)
            ->where('request_json->offer_hash', $offer->offerHash())
            ->where('created_at', '>=', now()->subSeconds(self::DOUBLE_SUBMIT_WINDOW_SECONDS))
            ->latest('created_at')
            ->first();

        if ($duplicate !== null) {
            return $duplicate;
        }

        $request = new OrderRequest(
            networkId: DomainSeparation::NETWORK_ID,
            orderId: (string) Str::uuid(),
            offerHash: $offer->offerHash(),
            sellerEndpointId: $offer->sellerEndpointId,
            signerEndpointBindingHash: $offer->signerEndpointBindingHash,
            buyerNodePubkey: $buyerKey->publicKey(),
            requestedProductId: $offer->productId,
            requestedKind: $offer->kind,
            requestedTermDays: $requestedTermDays,
            acceptedTermsHash: $product->termsHash,
            buyerReplyAddress: $buyerReplyAddress,
            buyerNote: $buyerNote,
            createdAt: $now,
            nonce: bin2hex(random_bytes(16)),
        );
        $signed = $request->withSignature($buyerKey->sign($request->signingBytes()));

        $record = OrderRecord::query()->create([
            'order_id' => $signed->orderId,
            'role' => 'buyer',
            'vertical' => $vertical->value,
            'counterparty_endpoint_id' => $offer->sellerEndpointId,
            'seller_cert_id' => $offer->sellerCertId,
            'status' => OrderStatus::Submitted->value,
            'request_json' => $signed->toArray(),
        ]);

        $this->messenger->send($offer->sellerEndpointId, OrderTopic::MSG_ORDER_REQUEST, $signed->orderId, $signed->toArray());

        return $record;
    }

    public function reportPayment(
        string $orderId,
        string $transferReference,
        int $transferTimeClaimed,
        int $amountClaimed,
        ?string $proofBlobId,
        SigningKey $buyerKey,
        int $now,
    ): OrderRecord {
        $record = OrderRecords::require($orderId, 'buyer');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::PaymentReported);

        $reported = new PaymentReported($record->request_json['network_id'], $orderId, $transferReference, $transferTimeClaimed, $amountClaimed, $proofBlobId);
        $signed = $reported->withSignature($buyerKey->sign($reported->signingBytes()));

        $record->update(['status' => OrderStatus::PaymentReported->value, 'payment_reported_json' => $signed->toArray()]);

        // counterparty comes from the column: request_json differs per vertical
        $this->messenger->send(OrderRecords::counterpartyOf($record), OrderTopic::MSG_PAYMENT_REPORTED, $orderId, $signed->toArray());

        return $record->refresh();
    }

    public function cancel(string $orderId, string $reasonCode, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'buyer');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Cancelled);
        $record->update(['status' => OrderStatus::Cancelled->value, 'reason_code' => $reasonCode]);

        $this->messenger->sendStatusNotice(OrderRecords::counterpartyOf($record), $orderId, OrderStatus::Cancelled, $reasonCode, $now);

        return $record->refresh();
    }

    public function accept(
        string $orderId,
        int $amountMinor,
        string $currency,
        int $paymentDeadline,
        string $paymentInstructions,
        SigningKey $sellerKey,
        int $now,
    ): OrderRecord {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Accepted);

        $request = OrderRequest::fromArray($record->request_json);

        $accepted = new OrderAccepted($request->networkId, $orderId, $request->offerHash, $amountMinor, $currency, $paymentDeadline, $paymentInstructions);
        $signed = $accepted->withSignature($sellerKey->sign($accepted->signingBytes()));

        $record->update(['status' => OrderStatus::Accepted->value, 'accepted_json' => $signed->toArray()]);

        $this->messenger->send(OrderRecords::counterpartyOf($record), OrderTopic::MSG_ORDER_ACCEPTED, $orderId, $signed->toArray());

        return $record->refresh();
    }

    public function reject(string $orderId, string $reasonCode, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Rejected);
        $record->update(['status' => OrderStatus::Rejected->value, 'reason_code' => $reasonCode]);

        $this->messenger->sendStatusNotice(OrderRecords::counterpartyOf($record), $orderId, OrderStatus::Rejected, $reasonCode, $now);

        return $record->refresh();
    }

    /**
     * Seller closes a lingering order after the payment deadline; there is no auto-expire (see `OrderStatus::Expired`).
     *
     * @throws RuntimeException status is not `accepted`, or the deadline has not passed.
     */
    public function expire(string $orderId, string $reasonCode, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Expired);

        // rows without a deadline (pre-`accepted_json`) are allowed
        $deadline = $record->accepted_json['payment_deadline'] ?? null;
        if ($deadline !== null && $now < (int) $deadline) {
            $daysLeft = (int) ceil(((int) $deadline - $now) / 86400);
            throw new RuntimeException("Payment deadline of order {$orderId} has not passed ({$daysLeft} days left) — it cannot be expired yet.");
        }

        $record->update(['status' => OrderStatus::Expired->value, 'reason_code' => $reasonCode]);

        $this->messenger->sendStatusNotice(OrderRecords::counterpartyOf($record), $orderId, OrderStatus::Expired, $reasonCode, $now);

        return $record->refresh();
    }

    /** Idempotent. The receiver decides the vertical, never the message, so a sender cannot claim "license" to open the `approved` path. */
    public function ingestIncomingRequest(array $requestArray, OrderVertical $vertical = OrderVertical::License): void
    {
        $orderId = $requestArray['order_id'];
        if (OrderRecords::find($orderId, 'seller') !== null) {
            return; // mailbox is at-least-once
        }

        OrderRecord::query()->create([
            'order_id' => $orderId,
            'role' => 'seller',
            'vertical' => $vertical->value,
            'counterparty_endpoint_id' => $requestArray['buyer_reply_address']['endpoint_id'] ?? null,
            // derived locally from the verified catalog, never claimed by the sender
            'seller_cert_id' => OrderSellerResolver::certIdFromOfferHash($requestArray['offer_hash'] ?? null),
            'status' => OrderStatus::Submitted->value,
            'request_json' => $requestArray,
        ]);
    }

    public function ingestAccepted(array $acceptedArray): void
    {
        $record = OrderRecords::find($acceptedArray['order_id'], 'buyer');
        if ($record === null || $record->status !== OrderStatus::Submitted->value) {
            return;
        }
        $record->update(['status' => OrderStatus::Accepted->value, 'accepted_json' => $acceptedArray]);
    }

    public function ingestPaymentReported(array $reportedArray): void
    {
        $record = OrderRecords::find($reportedArray['order_id'], 'seller');
        if ($record === null || $record->status !== OrderStatus::Accepted->value) {
            return;
        }
        $record->update(['status' => OrderStatus::PaymentReported->value, 'payment_reported_json' => $reportedArray]);
    }

    public function ingestStatusNotice(array $notice): void
    {
        $orderId = $notice['order_id'] ?? null;
        $status = OrderStatus::tryFrom($notice['status'] ?? '');
        if ($orderId === null || $status === null) {
            return;
        }

        // one row per order_id per node (buyer XOR seller)
        $record = OrderRecord::query()->where('order_id', $orderId)->first();
        if ($record === null || ! OrderRecords::stateMachineFor($record)->allows(OrderStatus::from($record->status), $status)) {
            return;
        }

        $record->update(['status' => $status->value, 'reason_code' => $notice['reason_code'] ?? null]);
    }
}
