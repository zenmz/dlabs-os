<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderTopic;
use App\Events\P2pInboundEvent;
use App\Plugins\DMarket\Listeners\LicenseOrderMailboxListener;
use App\Plugins\DMarket\Order\OrderRequest;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/** Synthetic P2pInboundEvent frames, no real daemon (same pattern as LicenseBundleMailboxTest). */
class LicenseOrderMailboxListenerTest extends TestCase
{
    use RefreshDatabase;

    private function syntheticRequestArray(string $orderId = 'order-x'): array
    {
        $request = new OrderRequest(
            'dlabsos-production-v1', $orderId, str_repeat('aa', 32), 'seller-endpoint', null,
            str_repeat('11', 32), 'plugin:foo', 'lifetime', null, str_repeat('bb', 32),
            new BuyerReplyAddress('buyer-endpoint', str_repeat('cc', 32), 5000), null, 1000, 'nonce-1',
        );

        return $request->withSignature('deadbeef')->toArray();
    }

    public function test_listener_ingests_order_request_and_creates_seller_record(): void
    {
        $frame = [
            'type' => 'mailbox', 'app' => OrderTopic::APP, 'msg_type' => OrderTopic::MSG_ORDER_REQUEST,
            'id' => 'order-x:order-request', 'payload' => json_encode($this->syntheticRequestArray()),
        ];

        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));

        $record = OrderRecord::query()->where('order_id', 'order-x')->where('role', 'seller')->first();
        $this->assertNotNull($record);
        $this->assertSame(OrderStatus::Submitted->value, $record->status);
    }

    public function test_listener_ignores_non_mailbox_frame_type(): void
    {
        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'feed', 'app' => OrderTopic::APP]));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_ignores_other_app_frames(): void
    {
        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent([
            'type' => 'mailbox', 'app' => 'dmarket-license', 'msg_type' => 'order-request', 'id' => 'x', 'payload' => '{}',
        ]));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_unknown_msg_type_does_not_throw(): void
    {
        $frame = [
            'type' => 'mailbox', 'app' => OrderTopic::APP, 'msg_type' => 'unknown-type',
            'id' => 'x', 'payload' => json_encode(['order_id' => 'order-x']),
        ];

        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_corrupt_payload_does_not_throw_out(): void
    {
        $frame = [
            'type' => 'mailbox', 'app' => OrderTopic::APP, 'msg_type' => OrderTopic::MSG_ORDER_REQUEST,
            'id' => 'x', 'payload' => 'bukan json valid {{{',
        ];

        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_dedupes_duplicate_order_request_silently(): void
    {
        $frame = [
            'type' => 'mailbox', 'app' => OrderTopic::APP, 'msg_type' => OrderTopic::MSG_ORDER_REQUEST,
            'id' => 'order-x:order-request', 'payload' => json_encode($this->syntheticRequestArray()),
        ];

        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));
        $listener->handle(new P2pInboundEvent($frame));

        $this->assertSame(1, OrderRecord::query()->where('order_id', 'order-x')->count());
    }
}
