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

/** Pola persis LicenseBundleMailboxTest (Fase 4) — frame P2pInboundEvent sintetis, tanpa daemon nyata. */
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

    public function test_listener_ingest_order_request_bikin_record_seller(): void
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

    public function test_listener_abaikan_frame_type_bukan_mailbox(): void
    {
        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'feed', 'app' => OrderTopic::APP]));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_abaikan_frame_app_lain(): void
    {
        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent([
            'type' => 'mailbox', 'app' => 'dmarket-license', 'msg_type' => 'order-request', 'id' => 'x', 'payload' => '{}',
        ]));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_msg_type_tak_dikenal_tak_lempar_exception(): void
    {
        $frame = [
            'type' => 'mailbox', 'app' => OrderTopic::APP, 'msg_type' => 'unknown-type',
            'id' => 'x', 'payload' => json_encode(['order_id' => 'order-x']),
        ];

        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_payload_rusak_tak_lempar_exception_keluar(): void
    {
        $frame = [
            'type' => 'mailbox', 'app' => OrderTopic::APP, 'msg_type' => OrderTopic::MSG_ORDER_REQUEST,
            'id' => 'x', 'payload' => 'bukan json valid {{{',
        ];

        $listener = $this->app->make(LicenseOrderMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));

        $this->assertSame(0, OrderRecord::query()->count());
    }

    public function test_listener_ingest_order_request_duplikat_dedupe_diam_diam(): void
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
