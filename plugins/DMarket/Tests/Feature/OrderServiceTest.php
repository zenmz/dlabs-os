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

/**
 * Protokol order BERSAMA — tiga langkah pertama yang dipakai kedua vertikal.
 * Ujung transaksi lisensi diuji terpisah di
 * `App\Plugins\DMarketIssuance\Tests\Feature\LicenseOrderApprovalTest`.
 *
 * Simulasi 2 pihak (buyer & seller) di SATU DB test (bukan 2 proses/mesin terpisah
 * seperti smoke test nyata Fase 3/4) — tiap aksi party sendiri diikuti `ingest*()`
 * party lawan, persis peran `LicenseOrderMailboxListener` di produksi.
 */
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

    /** submit() untuk offer yang SUDAH diterbitkan — beda dari submitOrder() yang menerbitkan offer baru tiap panggilan. */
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

    /** Order yang sudah sampai `accepted` di sisi SELLER, dengan tenggat bayar yang ditentukan test. */
    private function acceptedSellerRecord(OrderService $orders, string $offerId, int $deadline): OrderRecord
    {
        $buyerRecord = $this->submitOrder($orders, $offerId);
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        return $orders->accept($buyerRecord->order_id, 10000, 'idr', $deadline, 'transfer ke bank X', $this->sellerKey(), 1100);
    }

    public function test_alur_bersama_submit_accept_report_payment(): void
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

    public function test_reject_transisi_lokal_tanpa_wire_object_signed(): void
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $this->submitOrder($orders);
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        $rejected = $orders->reject($buyerRecord->order_id, 'produk-habis', 1100);
        $this->assertSame(OrderStatus::Rejected->value, $rejected->status);
        $this->assertSame('seller', $rejected->role);
        $this->assertSame('produk-habis', $rejected->reason_code);
    }

    public function test_cancel_transisi_lokal(): void
    {
        $orders = $this->app->make(OrderService::class);
        $record = $this->submitOrder($orders);

        $cancelled = $orders->cancel($record->order_id, 'berubah-pikiran', 1100);
        $this->assertSame(OrderStatus::Cancelled->value, $cancelled->status);
    }

    public function test_submit_ditolak_kalau_recipient_bukan_kontak_dikenal(): void
    {
        $orders = $this->app->make(OrderService::class);
        // endpoint_id offer ini SENGAJA beda dari yang dimock listContacts() — seller belum jadi kontak.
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

    // --- Anti-sintetis (slice 6A): offer_hash/product_id/accepted_terms_hash SELALU dari MarketStore ---

    public function test_submit_mengisi_field_dari_offer_dan_product_terverifikasi_bukan_input_manual(): void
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

    public function test_submit_offer_id_tak_dikenal_ditolak(): void
    {
        $orders = $this->app->make(OrderService::class);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/tidak ditemukan atau belum terverifikasi/');
        $orders->submit(
            offerId: 'offer-tak-pernah-dipublish',
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
    }

    /**
     * Cert seller dicabut SESUDAH offer-nya terlanjur valid — gerbang beli harus
     * ikut tertutup. Revocation cuma berlaku saat ingest akan membiarkan offer
     * yang sudah `valid` tetap bisa dipesan selamanya.
     */
    public function test_submit_offer_dari_cert_yang_dicabut_belakangan_ditolak(): void
    {
        $orders = $this->app->make(OrderService::class);
        $this->publishOffer('offer-seller-dicabut');

        // Kontrol positif: sebelum revoke, offer memang bisa di-resolve.
        $this->assertNotNull($this->app->make(MarketStore::class)->verifiedOfferById('offer-seller-dicabut'));

        $revoke = $this->certRevokeEvent('ae-revoke-seller', self::SELLER_CERT_ID, 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($revoke);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/tidak ditemukan atau belum terverifikasi/');
        $orders->submit(
            offerId: 'offer-seller-dicabut',
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
    }

    // --- Penjaga kirim-ganda (OrderService::DOUBLE_SUBMIT_WINDOW_SECONDS) ---

    public function test_dua_submit_beruntun_utk_offer_sama_mengembalikan_order_yang_sama(): void
    {
        $orders = $this->app->make(OrderService::class);
        $this->publishOffer('offer-klik-ganda');

        $pertama = $this->submitOfferId($orders, 'offer-klik-ganda');
        $kedua = $this->submitOfferId($orders, 'offer-klik-ganda');

        $this->assertSame($pertama->order_id, $kedua->order_id);
        $this->assertSame(1, OrderRecord::query()->where('role', 'buyer')->count());
    }

    /** Memesan offer yang sama dua kali itu sah — yang dijaga cuma dua klik dalam hitungan detik. */
    public function test_submit_lagi_di_luar_jendela_menghasilkan_order_baru(): void
    {
        $orders = $this->app->make(OrderService::class);
        $this->publishOffer('offer-beli-lagi');

        $pertama = $this->submitOfferId($orders, 'offer-beli-lagi');
        // Geser mundur ke luar jendela penjaga, seolah order pertama dibuat semenit lalu.
        $pertama->forceFill(['created_at' => now()->subSeconds(120)])->save();

        $kedua = $this->submitOfferId($orders, 'offer-beli-lagi');

        $this->assertNotSame($pertama->order_id, $kedua->order_id);
        $this->assertSame(2, OrderRecord::query()->where('role', 'buyer')->count());
    }

    // --- Hangus (jalan keluar penjual dari order accepted yang menggantung) ---

    public function test_expire_sesudah_tenggat_menutup_order_dan_memberi_tahu_buyer(): void
    {
        $orders = $this->app->make(OrderService::class);
        $sellerRecord = $this->acceptedSellerRecord($orders, 'offer-hangus', deadline: 2000);

        $expired = $orders->expire($sellerRecord->order_id, 'payment-deadline-passed', now: 2001);

        $this->assertSame(OrderStatus::Expired->value, $expired->status);
        $this->assertSame('payment-deadline-passed', $expired->reason_code);
    }

    /** Tenggat itu janji penjual sendiri — kalau boleh dibatalkan kapan saja, angkanya tak bermakna. */
    public function test_expire_sebelum_tenggat_ditolak(): void
    {
        $orders = $this->app->make(OrderService::class);
        $sellerRecord = $this->acceptedSellerRecord($orders, 'offer-belum-tenggat', deadline: 9000);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/[Tt]enggat/');
        $orders->expire($sellerRecord->order_id, 'payment-deadline-passed', now: 2000);
    }

    public function test_expire_dari_status_selain_accepted_ditolak_state_machine(): void
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $this->submitOrder($orders, 'offer-hangus-terlalu-dini');
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/tak legal/');
        $orders->expire($buyerRecord->order_id, 'payment-deadline-passed', now: 9999);
    }

    /** Buyer tak punya baris role=seller — menghanguskan order orang lain mustahil. */
    public function test_expire_butuh_baris_seller(): void
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $this->submitOrder($orders, 'offer-hangus-tanpa-seller');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/tak ditemukan di record lokal/');
        $orders->expire($buyerRecord->order_id, 'payment-deadline-passed', now: 9999);
    }

    // -----------------------------------------------------------------
    // M0 — protokol bersama harus jalan TANPA mesin penerbitan lisensi
    // -----------------------------------------------------------------

    /**
     * Inti pemisahan M0: `OrderService` dibangun LANGSUNG (bukan lewat container,
     * yang bisa menyembunyikan dependensi tersembunyi) dengan hanya dua kolaborator.
     * Kalau suatu saat penerbitan lisensi merembes balik ke protokol bersama, test
     * ini yang gagal duluan — bukan review manusia.
     */
    public function test_order_barang_fisik_berjalan_tanpa_satu_pun_objek_penerbitan_lisensi(): void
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
        // Tak ada lisensi yang lahir di sepanjang alur ini.
        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_order_barang_fisik_tak_bisa_naik_ke_approved(): void
    {
        $orders = $this->app->make(OrderService::class);

        $buyerRecord = $this->submitOrder($orders, 'offer-fisik-2', OrderVertical::Marketplace);
        $orders->ingestIncomingRequest($buyerRecord->request_json, OrderVertical::Marketplace);
        $sellerRecord = $orders->accept($buyerRecord->order_id, 25000, 'idr', 3000, 'transfer', $this->sellerKey(), 1100);
        $orders->ingestAccepted($sellerRecord->accepted_json);
        $buyerRecord = $orders->reportPayment($buyerRecord->order_id, 'trx-2', 1150, 25000, null, $this->buyerKey(), 1200);
        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);

        // Notice `order-status` dari luar pun tak bisa mendorongnya ke approved.
        $orders->ingestStatusNotice([
            'order_id' => $buyerRecord->order_id,
            'status' => OrderStatus::Approved->value,
            'reason_code' => 'dipaksa-dari-luar',
        ]);

        $this->assertSame(OrderStatus::PaymentReported->value, $buyerRecord->fresh()->status);
    }

    public function test_order_lama_tanpa_kolom_vertical_dibaca_sebagai_lisensi(): void
    {
        $orders = $this->app->make(OrderService::class);
        $record = $this->submitOrder($orders, 'offer-lama');

        // Baris peninggalan sebelum kolom `vertical` ada.
        OrderRecord::query()->where('order_id', $record->order_id)->update(['vertical' => '']);

        $orders->ingestIncomingRequest($record->request_json);
        $seller = $orders->accept($record->order_id, 10000, 'idr', 3000, 'transfer', $this->sellerKey(), 1100);

        $this->assertSame(OrderStatus::Accepted->value, $seller->status);
    }
}
