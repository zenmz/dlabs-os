<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderMessenger;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Plugins\DMarket\Catalog\MarketStore;
use App\Plugins\DMarket\Order\OrderService;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use App\Plugins\DMarket\Tests\Concerns\BuildsOrderFixtures;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use RuntimeException;
use Tests\TestCase;

/** Shared order protocol (first three steps); buyer and seller are simulated in ONE test DB, each action followed by the other party's `ingest*()` like `LicenseOrderMailboxListener` in production. */
class OrderServiceTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsOrderFixtures;
    use RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootOrderFixtures();
    }

    /** submit() for an ALREADY published offer, unlike submitOrder() which publishes a new offer per call. */
    private function submitOfferId(OrderService $orders, string $offerId): OrderRecord
    {
        return $orders->submit(
            offerId: $offerId,
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
    }

    /** An order that reached `accepted` on the SELLER side, with a test-chosen payment deadline. */
    private function acceptedSellerRecord(OrderService $orders, string $offerId, int $deadline): OrderRecord
    {
        $buyerRecord = $this->submitOrder($orders, $offerId);
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        return $orders->accept($buyerRecord->order_id, 10000, 'idr', $deadline, 'transfer ke bank X', $this->sellerKey(), 1100);
    }

    public function test_shared_flow_submit_accept_report_payment(): void
    {
        $orders = $this->app->make(OrderService::class);

        $buyerRecord = $this->submitOrder($orders);
        $this->assertSame(OrderStatus::Submitted->value, $buyerRecord->status);
        $this->assertSame('buyer', $buyerRecord->role);

        $orders->ingestIncomingRequest($buyerRecord->request_json);

        $sellerRecord = $orders->accept($buyerRecord->order_id, 10000, 'idr', 3000, 'transfer ke bank X', $this->sellerKey(), 1100);
        $this->assertSame(OrderStatus::Accepted->value, $sellerRecord->status);

        $orders->ingestAccepted($sellerRecord->accepted_json);

        $buyerRecord = $orders->reportPayment($buyerRecord->order_id, 'trx-1', 1150, 10000, null, $this->buyerKey(), 1200);
        $this->assertSame(OrderStatus::PaymentReported->value, $buyerRecord->status);

        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);
        $this->assertSame(OrderStatus::PaymentReported->value, $sellerRecord->fresh()->status);
    }

    public function test_reject_is_a_local_transition_without_signed_wire_object(): void
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $this->submitOrder($orders);
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        $rejected = $orders->reject($buyerRecord->order_id, 'produk-habis', 1100);
        $this->assertSame(OrderStatus::Rejected->value, $rejected->status);
        $this->assertSame('seller', $rejected->role);
        $this->assertSame('produk-habis', $rejected->reason_code);
    }

    public function test_cancel_is_a_local_transition(): void
    {
        $orders = $this->app->make(OrderService::class);
        $record = $this->submitOrder($orders);

        $cancelled = $orders->cancel($record->order_id, 'berubah-pikiran', 1100);
        $this->assertSame(OrderStatus::Cancelled->value, $cancelled->status);
    }

    public function test_submit_is_rejected_when_recipient_is_not_a_known_contact(): void
    {
        $orders = $this->app->make(OrderService::class);
        // The offer endpoint_id deliberately differs from the mocked listContacts(); the seller is not a contact yet.
        $offer = $this->publishOffer('offer-endpoint-asing', endpointId: 'endpoint-asing');

        $this->expectException(RuntimeException::class);
        $orders->submit(
            offerId: $offer->offerId,
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
    }

    public function test_submit_fills_fields_from_verified_offer_and_product_not_manual_input(): void
    {
        $orders = $this->app->make(OrderService::class);
        $offer = $this->publishOffer('offer-anti-sintetis');
        $product = $this->productDefinition('plugin:foo', self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED);

        $record = $orders->submit(
            offerId: $offer->offerId,
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );

        $this->assertSame($offer->offerHash(), $record->request_json['offer_hash']);
        $this->assertSame($offer->productId, $record->request_json['requested_product_id']);
        $this->assertSame($offer->kind, $record->request_json['requested_kind']);
        $this->assertSame($offer->sellerEndpointId, $record->request_json['seller_endpoint_id']);
        $this->assertSame($product->termsHash, $record->request_json['accepted_terms_hash']);
    }

    public function test_submit_unknown_offer_id_is_rejected(): void
    {
        $orders = $this->app->make(OrderService::class);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/not found or not yet verified/');
        $orders->submit(
            offerId: 'offer-tak-pernah-dipublish',
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
    }

    // Seller cert revoked AFTER its offer became valid: the buy gate must close too.
    public function test_submit_offer_from_later_revoked_cert_is_rejected(): void
    {
        $orders = $this->app->make(OrderService::class);
        $this->publishOffer('offer-seller-dicabut');

        // Positive control: the offer resolves before revoke.
        $this->assertNotNull($this->app->make(MarketStore::class)->verifiedOfferById('offer-seller-dicabut'));

        $revoke = $this->certRevokeEvent('ae-revoke-seller', self::SELLER_CERT_ID, 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($revoke);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/not found or not yet verified/');
        $orders->submit(
            offerId: 'offer-seller-dicabut',
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
    }

    public function test_two_consecutive_submits_for_same_offer_return_the_same_order(): void
    {
        $orders = $this->app->make(OrderService::class);
        $this->publishOffer('offer-klik-ganda');

        $pertama = $this->submitOfferId($orders, 'offer-klik-ganda');
        $kedua = $this->submitOfferId($orders, 'offer-klik-ganda');

        $this->assertSame($pertama->order_id, $kedua->order_id);
        $this->assertSame(1, OrderRecord::query()->where('role', 'buyer')->count());
    }

    /** Ordering the same offer twice is legitimate; only two clicks within seconds are guarded. */
    public function test_submit_again_outside_the_window_creates_a_new_order(): void
    {
        $orders = $this->app->make(OrderService::class);
        $this->publishOffer('offer-beli-lagi');

        $pertama = $this->submitOfferId($orders, 'offer-beli-lagi');
        // Shift back outside the guard window, as if the first order was made a minute ago.
        $pertama->forceFill(['created_at' => now()->subSeconds(120)])->save();

        $kedua = $this->submitOfferId($orders, 'offer-beli-lagi');

        $this->assertNotSame($pertama->order_id, $kedua->order_id);
        $this->assertSame(2, OrderRecord::query()->where('role', 'buyer')->count());
    }

    public function test_expire_after_deadline_closes_order_and_notifies_buyer(): void
    {
        $orders = $this->app->make(OrderService::class);
        $sellerRecord = $this->acceptedSellerRecord($orders, 'offer-hangus', deadline: 2000);

        $expired = $orders->expire($sellerRecord->order_id, 'payment-deadline-passed', now: 2001);

        $this->assertSame(OrderStatus::Expired->value, $expired->status);
        $this->assertSame('payment-deadline-passed', $expired->reason_code);
    }

    /** The deadline is the seller's own promise; if cancellable anytime it would be meaningless. */
    public function test_expire_before_deadline_is_rejected(): void
    {
        $orders = $this->app->make(OrderService::class);
        $sellerRecord = $this->acceptedSellerRecord($orders, 'offer-belum-tenggat', deadline: 9000);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/deadline/i');
        $orders->expire($sellerRecord->order_id, 'payment-deadline-passed', now: 2000);
    }

    public function test_expire_from_status_other_than_accepted_is_rejected_by_state_machine(): void
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $this->submitOrder($orders, 'offer-hangus-terlalu-dini');
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/Illegal order transition/');
        $orders->expire($buyerRecord->order_id, 'payment-deadline-passed', now: 9999);
    }

    /** The buyer has no role=seller row, so expiring someone else's order is impossible. */
    public function test_expire_needs_seller_row(): void
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $this->submitOrder($orders, 'offer-hangus-tanpa-seller');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/not found in local records/');
        $orders->expire($buyerRecord->order_id, 'payment-deadline-passed', now: 9999);
    }

    // OrderService is built DIRECTLY (not via the container) with two collaborators, so license issuance cannot leak back in unnoticed.
    public function test_physical_goods_order_runs_without_any_license_issuance_object(): void
    {
        $orders = new OrderService(
            new OrderMessenger($this->app->make(P2pService::class)),
            $this->app->make(MarketStore::class),
        );

        $buyerRecord = $this->submitOrder($orders, 'offer-fisik', OrderVertical::Marketplace);
        $this->assertSame(OrderVertical::Marketplace->value, $buyerRecord->vertical);

        $orders->ingestIncomingRequest($buyerRecord->request_json, OrderVertical::Marketplace);

        $sellerRecord = $orders->accept($buyerRecord->order_id, 25000, 'idr', 3000, 'transfer + ongkir', $this->sellerKey(), 1100);
        $this->assertSame(OrderStatus::Accepted->value, $sellerRecord->status);

        $orders->ingestAccepted($sellerRecord->accepted_json);
        $buyerRecord = $orders->reportPayment($buyerRecord->order_id, 'trx-fisik', 1150, 25000, null, $this->buyerKey(), 1200);

        $this->assertSame(OrderStatus::PaymentReported->value, $buyerRecord->status);
        // No license is born anywhere in this flow.
        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_physical_goods_order_cannot_reach_approved(): void
    {
        $orders = $this->app->make(OrderService::class);

        $buyerRecord = $this->submitOrder($orders, 'offer-fisik-2', OrderVertical::Marketplace);
        $orders->ingestIncomingRequest($buyerRecord->request_json, OrderVertical::Marketplace);
        $sellerRecord = $orders->accept($buyerRecord->order_id, 25000, 'idr', 3000, 'transfer', $this->sellerKey(), 1100);
        $orders->ingestAccepted($sellerRecord->accepted_json);
        $buyerRecord = $orders->reportPayment($buyerRecord->order_id, 'trx-2', 1150, 25000, null, $this->buyerKey(), 1200);
        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);

        // Even an outside `order-status` notice cannot push it to approved.
        $orders->ingestStatusNotice([
            'order_id' => $buyerRecord->order_id,
            'status' => OrderStatus::Approved->value,
            'reason_code' => 'dipaksa-dari-luar',
        ]);

        $this->assertSame(OrderStatus::PaymentReported->value, $buyerRecord->fresh()->status);
    }

    public function test_old_order_without_vertical_column_reads_as_license(): void
    {
        $orders = $this->app->make(OrderService::class);
        $record = $this->submitOrder($orders, 'offer-lama');

        // Legacy row from before the `vertical` column existed.
        OrderRecord::query()->where('order_id', $record->order_id)->update(['vertical' => '']);

        $orders->ingestIncomingRequest($record->request_json);
        $seller = $orders->accept($record->order_id, 10000, 'idr', 3000, 'transfer', $this->sellerKey(), 1100);

        $this->assertSame(OrderStatus::Accepted->value, $seller->status);
    }
}
