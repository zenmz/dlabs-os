<?php

namespace App\Plugins\DMarket\Listeners;

use App\Commerce\Order\OrderTopic;
use App\Events\OrderInboxChanged;
use App\Events\P2pInboundEvent;
use App\Plugins\DMarket\Jobs\FetchPurchasedArtifactJob;
use App\Plugins\DMarket\Order\LicenseOrderInbox;
use App\Plugins\DMarket\Order\OrderService;
use Illuminate\Support\Facades\Log;
use Throwable;

/** Receives license-order mailbox frames (app=dmarket-order) and dispatches by msg_type; a bad frame is logged, never thrown. */
class LicenseOrderMailboxListener
{
    public function __construct(
        private readonly OrderService $orders,
        private readonly LicenseOrderInbox $licenseOrders,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'mailbox') {
            return;
        }
        if (($frame['app'] ?? null) !== OrderTopic::APP) {
            return;
        }

        $decoded = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($decoded)) {
            return;
        }

        $handler = $this->handlers()[$frame['msg_type'] ?? ''] ?? null;

        // goods-vertical frames share this mailbox app and are handled by DMarketGoods; stopping here avoids a double screen refresh
        if ($handler === null) {
            return;
        }

        try {
            $handler($decoded);

            // after the frame is processed: tell the screen its list may be stale
            OrderInboxChanged::dispatch((string) $frame['msg_type']);
        } catch (Throwable $e) {
            Log::warning('LicenseOrderMailboxListener: failed to process license order frame', [
                'msg_type' => $frame['msg_type'] ?? null,
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }

    /** @return array<string, callable(array): void> */
    private function handlers(): array
    {
        return [
            OrderTopic::MSG_ORDER_REQUEST => fn (array $d) => $this->orders->ingestIncomingRequest($d),
            OrderTopic::MSG_ORDER_ACCEPTED => fn (array $d) => $this->orders->ingestAccepted($d),
            OrderTopic::MSG_PAYMENT_REPORTED => fn (array $d) => $this->orders->ingestPaymentReported($d),
            OrderTopic::MSG_ORDER_APPROVED => fn (array $d) => $this->onApproved($d),
            'order-status' => fn (array $d) => $this->orders->ingestStatusNotice($d),
        ];
    }

    /** Order approved: process the license, then QUEUE the artifact fetch since a blob pull could stall the SSE stream for tens of seconds. */
    private function onApproved(array $decoded): void
    {
        $this->licenseOrders->ingestApproved($decoded);

        $orderId = (string) ($decoded['order_id'] ?? '');
        if ($orderId !== '') {
            FetchPurchasedArtifactJob::dispatch($orderId);
        }
    }
}
