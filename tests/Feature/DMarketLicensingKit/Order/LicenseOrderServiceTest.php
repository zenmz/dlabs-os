<?php

namespace Tests\Feature\DMarketLicensingKit\Order;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderService;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\Models\StoredVendorOffer;
use DLabs\DMarketLicensingKit\Order\LicenseOrderService;
use DLabs\DMarketLicensingKit\Order\OrderSellerMismatchException;
use Illuminate\Foundation\Testing\RefreshDatabase;
use RuntimeException;
use Tests\Feature\Commerce\Concerns\BuildsOrderFixtures;
use Tests\TestCase;

/**
 * Ujung transaksi VERTIKAL LISENSI — `approve()` (terbitkan IssuerEvent + kirim
 * LicenseBundle), `ingestApproved()`, dan `markDelivered()`.
 *
 * Tiga langkah pertama order diuji terpisah di
 * `Tests\Feature\Commerce\OrderServiceTest`; di sini fokusnya justru apa yang
 * TIDAK boleh dipakai vertikal lain.
 */
class LicenseOrderServiceTest extends TestCase
{
    use BuildsOrderFixtures;
    use RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootOrderFixtures();
    }

    /** Bawa order sampai `payment_reported` lewat protokol bersama. */
    private function orderSiapApprove(string $offerId = 'offer-1', OrderVertical $vertical = OrderVertical::License): OrderRecord
    {
        $orders = $this->app->make(OrderService::class);

        $buyerRecord = $this->submitOrder($orders, $offerId, $vertical);
        $orders->ingestIncomingRequest($buyerRecord->request_json, $vertical);
        $sellerRecord = $orders->accept($buyerRecord->order_id, 10000, 'idr', 3000, 'transfer ke bank X', $this->sellerKey(), 1100);
        $orders->ingestAccepted($sellerRecord->accepted_json);
        $buyerRecord = $orders->reportPayment($buyerRecord->order_id, 'trx-1', 1150, 10000, null, $this->buyerKey(), 1200);
        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);

        return $sellerRecord->fresh();
    }

    public function test_happy_path_approve_sampai_delivered(): void
    {
        $licenseOrders = $this->app->make(LicenseOrderService::class);
        $sellerRecord = $this->orderSiapApprove();

        $sellerRecord = $licenseOrders->approve($sellerRecord->order_id, self::SELLER_CERT_ID, $this->sellerKey(), 1300);
        $this->assertSame(OrderStatus::Approved->value, $sellerRecord->status);
        $this->assertNotNull($sellerRecord->license_id);
        $this->assertNotNull($sellerRecord->license_event_hash);

        $licenseOrders->ingestApproved($sellerRecord->approved_json);
        $buyerRecord = OrderRecord::query()->where('order_id', $sellerRecord->order_id)->where('role', 'buyer')->first();
        $this->assertSame(OrderStatus::Approved->value, $buyerRecord->status);
        $this->assertSame($sellerRecord->license_id, $buyerRecord->license_id);

        $licenseOrders->markDelivered($buyerRecord->order_id);
        $this->assertSame(OrderStatus::Delivered->value, $buyerRecord->fresh()->status);

        $this->assertSame(1, StoredIssuerEvent::query()->count());
    }

    public function test_approve_idempoten_tak_terbitkan_event_kedua(): void
    {
        $licenseOrders = $this->app->make(LicenseOrderService::class);
        $sellerRecord = $this->orderSiapApprove();

        $first = $licenseOrders->approve($sellerRecord->order_id, self::SELLER_CERT_ID, $this->sellerKey(), 1300);
        $second = $licenseOrders->approve($sellerRecord->order_id, self::SELLER_CERT_ID, $this->sellerKey(), 1400);

        $this->assertSame($first->license_id, $second->license_id);
        $this->assertSame($first->license_event_hash, $second->license_event_hash);
        $this->assertSame(1, StoredIssuerEvent::query()->count());
    }

    public function test_approve_sebelum_payment_reported_ditolak(): void
    {
        $orders = $this->app->make(OrderService::class);
        $licenseOrders = $this->app->make(LicenseOrderService::class);

        $buyerRecord = $this->submitOrder($orders);
        $orders->ingestIncomingRequest($buyerRecord->request_json);
        $sellerRecord = $orders->accept($buyerRecord->order_id, 10000, 'idr', 3000, 'transfer ke bank X', $this->sellerKey(), 1100);

        $this->expectException(RuntimeException::class);
        $licenseOrders->approve($sellerRecord->order_id, self::SELLER_CERT_ID, $this->sellerKey(), 1300);
    }

    /**
     * Order barang fisik yang sudah sampai `payment_reported` pun tak boleh bisa
     * diterbitkan lisensinya — walau pemanggilnya memegang cert issuer yang sah.
     */
    public function test_approve_menolak_order_vertikal_marketplace(): void
    {
        $licenseOrders = $this->app->make(LicenseOrderService::class);
        $sellerRecord = $this->orderSiapApprove('offer-fisik', OrderVertical::Marketplace);

        try {
            $licenseOrders->approve($sellerRecord->order_id, self::SELLER_CERT_ID, $this->sellerKey(), 1300);
            $this->fail('Order vertikal marketplace seharusnya ditolak jalur penerbitan lisensi.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('bukan vertikal lisensi', $e->getMessage());
        }

        $this->assertSame(0, StoredIssuerEvent::query()->count());
        $this->assertSame(OrderStatus::PaymentReported->value, $sellerRecord->fresh()->status);
    }

    /**
     * Satu node bisa memegang beberapa cert penjual sekaligus (admin sekaligus
     * reseller). "Key-nya ada di mesin ini" karena itu bukan bukti berwenang:
     * lisensi tak boleh terbit atas nama cert yang bukan pemilik offer.
     */
    public function test_approve_menolak_cert_yang_bukan_pemilik_offer(): void
    {
        $licenseOrders = $this->app->make(LicenseOrderService::class);
        $sellerRecord = $this->orderSiapApprove();

        $this->expectException(OrderSellerMismatchException::class);

        try {
            $licenseOrders->approve($sellerRecord->order_id, 'cert-orang-lain', $this->sellerKey(), 1300);
        } finally {
            $this->assertSame(0, StoredIssuerEvent::query()->count());
            $this->assertSame(OrderStatus::PaymentReported->value, $sellerRecord->fresh()->status);
        }
    }

    /**
     * Fail-CLOSED, bukan fail-open: kalau pemilik offer tak bisa ditentukan
     * sama sekali (kolom kosong DAN offer tak ada di katalog lokal),
     * penerbitan ditahan alih-alih diloloskan.
     */
    public function test_approve_menolak_order_yang_penjualnya_tak_bisa_ditentukan(): void
    {
        $licenseOrders = $this->app->make(LicenseOrderService::class);
        $sellerRecord = $this->orderSiapApprove();

        $sellerRecord->forceFill(['seller_cert_id' => null])->save();
        StoredVendorOffer::query()->delete();

        $this->expectException(OrderSellerMismatchException::class);

        try {
            $licenseOrders->approve($sellerRecord->order_id, self::SELLER_CERT_ID, $this->sellerKey(), 1300);
        } finally {
            $this->assertSame(0, StoredIssuerEvent::query()->count());
        }
    }
}
