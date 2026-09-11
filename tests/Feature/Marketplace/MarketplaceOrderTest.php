<?php

namespace Tests\Feature\Marketplace;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderService;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use App\Commerce\SigningKey;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Order\ContactRetention;
use App\Marketplace\Order\ContactStore;
use App\Marketplace\Order\DeliveryConfirmation;
use App\Marketplace\Order\DisputeNote;
use App\Marketplace\Order\ListingOrderAccepted;
use App\Marketplace\Order\ListingOrderRequest;
use App\Marketplace\Order\MarketplaceOrderService;
use App\Marketplace\Order\MarketplaceOrderTopic;
use App\Marketplace\Order\Models\OrderContact;
use App\Marketplace\Order\Shipment;
use App\Marketplace\Order\ShippingContact;
use App\Marketplace\Store\Models\StoredListing;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use RuntimeException;
use Tests\TestCase;

/**
 * Pemenuhan pesanan barang fisik (M3) — alur penuh sampai serah-terima, plus tiga
 * aturan keras dokumen: `received` hanya dari pembeli, PII cuma lewat mailbox
 * sesudah Accepted, dan sengketa dicatat tanpa pernah diputus
 * (52-marketplace/10-fulfillment-and-disputes.md).
 */
class MarketplaceOrderTest extends TestCase
{
    use RefreshDatabase;

    private const string SELLER = 'endpoint-penjual';

    private const string BUYER = 'endpoint-pembeli';

    /** @var array<int, array{recipient: string, type: string, payload: array}> */
    private array $sent = [];

    protected function setUp(): void
    {
        parent::setUp();

        $this->sent = [];

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->andReturn([
            ['endpoint_id' => self::SELLER], ['endpoint_id' => self::BUYER],
        ]);
        $p2p->shouldReceive('mailboxSend')->andReturnUsing(function ($recipient, $app, $type, $id, $payload) {
            $this->sent[] = compact('recipient', 'type', 'payload');
        });
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $this->app->instance(P2pService::class, $p2p);
    }

    // --- helper -------------------------------------------------------------

    private function key(int $seed): SigningKey
    {
        $seedHex = str_pad(dechex($seed), 64, '0', STR_PAD_LEFT);

        return new class($seedHex) implements SigningKey
        {
            public function __construct(private readonly string $seedHex) {}

            public function sign(string $bytes): string
            {
                return Canonical::sign($bytes, $this->seedHex);
            }

            public function publicKey(): string
            {
                return Canonical::keypairFromSeed($this->seedHex)['public_hex'];
            }
        };
    }

    private function buyerKey(): SigningKey
    {
        return $this->key(31);
    }

    private function sellerKey(): SigningKey
    {
        return $this->key(32);
    }

    private function service(): MarketplaceOrderService
    {
        return $this->app->make(MarketplaceOrderService::class);
    }

    private function contacts(): ContactStore
    {
        return $this->app->make(ContactStore::class);
    }

    private function storeListing(string $listingId = 'sapu-1'): Listing
    {
        $unsigned = new Listing(
            networkId: DomainSeparation::NETWORK_ID,
            listingId: $listingId,
            sellerSignerPubkey: $this->sellerKey()->publicKey(),
            sellerEndpointId: self::SELLER,
            sellerEncryptionPubkey: str_repeat('ab', 32),
            title: 'Sapu ijuk',
            description: 'gagang kayu',
            category: 'rumah-tangga',
            currency: 'IDR',
            amountMinor: 35000,
            shippingRegions: ['jawa-barat'],
            shippingNote: null,
            media: [],
            stockHint: Listing::STOCK_AVAILABLE,
            status: Listing::STATUS_ACTIVE,
            listingVersion: 1,
            publishedAt: 1000,
        );
        $listing = $unsigned->withSignature($unsigned->signWith(str_pad(dechex(32), 64, '0', STR_PAD_LEFT)));
        StoredListing::fromListing($listing)->save();

        return $listing;
    }

    private function contact(): ShippingContact
    {
        return new ShippingContact(
            recipientName: 'Budi Santoso',
            phone: '081234567890',
            addressLines: ['Jl. Merdeka No. 17', 'RT 03 RW 05, Cimahi'],
            postalCode: '40521',
            notes: 'titip ke satpam kalau tak ada orang',
        );
    }

    private function replyAddress(): BuyerReplyAddress
    {
        return new BuyerReplyAddress(self::BUYER, str_repeat('cc', 32), 99999);
    }

    /** Pembeli memesan, lalu penjual menerima pesanan yang sama di node-nya. */
    private function submitAndIngest(int $now = 2000): ListingOrderRequest
    {
        $this->storeListing();
        $record = $this->service()->submitFromListing(
            'sapu-1', 2, 'jawa-barat', $this->replyAddress(), null, $this->buyerKey(), $now
        );
        $this->service()->ingestIncomingRequest($record->request_json);

        return ListingOrderRequest::fromArray($record->request_json);
    }

    /** Jalankan sampai penjual sudah punya alamat pembeli & pembayaran dilaporkan. */
    private function upToPaymentReported(int $now = 2000): string
    {
        $request = $this->submitAndIngest($now);
        $orderId = $request->orderId;

        $accepted = $this->service()->accept($orderId, 70000, 15000, 'IDR', $now + 86400, 'transfer BCA 123', $this->sellerKey(), $now);
        $this->service()->ingestAccepted($accepted->accepted_json);

        $this->service()->sendContact($orderId, $this->contact(), $now);
        $this->service()->ingestContact(['order_id' => $orderId, 'contact' => $this->contact()->toArray()], $now);

        $this->app->make(OrderService::class)->reportPayment($orderId, 'TRX-1', $now, 85000, null, $this->buyerKey(), $now);
        $this->app->make(OrderService::class)->ingestPaymentReported(
            OrderRecords::require($orderId, 'buyer')->payment_reported_json
        );

        return $orderId;
    }

    private function sentTypes(): array
    {
        return array_map(fn (array $m) => $m['type'], $this->sent);
    }

    // --- alur penuh ---------------------------------------------------------

    public function test_alur_penuh_sampai_barang_diterima(): void
    {
        $orderId = $this->upToPaymentReported();

        $this->service()->ship($orderId, 'JNE', 'RESI-9', 2000 + 172800, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(
            OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100
        );

        $this->service()->confirmReceived($orderId, 'barangnya bagus', $this->buyerKey(), 2200);
        $this->service()->ingestReceived(
            OrderRecords::require($orderId, 'buyer')->fulfillment_json['delivery'], 2200
        );

        $this->assertSame(OrderStatus::Received->value, OrderRecords::require($orderId, 'buyer')->status);
        $this->assertSame(OrderStatus::Received->value, OrderRecords::require($orderId, 'seller')->status);
    }

    public function test_pesanan_marketplace_tak_pernah_bisa_mencapai_approved(): void
    {
        $orderId = $this->upToPaymentReported();
        $record = OrderRecords::require($orderId, 'seller');

        $this->assertSame(OrderVertical::Marketplace->value, $record->vertical);
        $this->assertFalse(
            OrderRecords::stateMachineFor($record)->allows(OrderStatus::PaymentReported, OrderStatus::Approved),
            'Order barang fisik TIDAK boleh punya jalan ke penerbitan lisensi.'
        );
    }

    public function test_pesanan_mengunci_hash_listing_yang_dilihat_pembeli(): void
    {
        $listing = $this->storeListing();
        $record = $this->service()->submitFromListing('sapu-1', 1, 'jawa-barat', $this->replyAddress(), null, $this->buyerKey(), 2000);

        $this->assertSame($listing->contentHash(), $record->request_json['listing_content_hash']);
        $this->assertSame(self::SELLER, $record->counterparty_endpoint_id);
    }

    public function test_pesan_listing_yang_tak_tersimpan_ditolak(): void
    {
        $this->expectException(RuntimeException::class);
        $this->service()->submitFromListing('tak-ada', 1, 'jawa-barat', $this->replyAddress(), null, $this->buyerKey(), 2000);
    }

    public function test_harga_final_memisahkan_barang_dan_ongkir(): void
    {
        $orderId = $this->submitAndIngest()->orderId;

        $record = $this->service()->accept($orderId, 70000, 15000, 'IDR', 99999, 'transfer', $this->sellerKey(), 2000);
        $accepted = ListingOrderAccepted::fromArray($record->accepted_json);

        $this->assertSame(70000, $accepted->itemMinor);
        $this->assertSame(15000, $accepted->shippingMinor);
        $this->assertSame(85000, $accepted->totalMinor());
    }

    // --- aturan keras -------------------------------------------------------

    public function test_penjual_tak_bisa_menyatakan_barangnya_diterima(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);

        // Tak ada baris role=buyer di "node penjual" selain fixture ini; yang dikunci
        // adalah confirmReceived() menuntut role=buyer, bukan sekadar status cocok.
        OrderRecord::query()->where('order_id', $orderId)->where('role', 'buyer')->delete();

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/role "buyer"/');
        $this->service()->confirmReceived($orderId, null, $this->sellerKey(), 2200);
    }

    public function test_kirim_kontak_sebelum_accepted_ditolak(): void
    {
        $this->submitAndIngest();
        $orderId = OrderRecord::query()->where('role', 'buyer')->value('order_id');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/setelah penjual menerima pesanan/');
        $this->service()->sendContact($orderId, $this->contact(), 2000);
    }

    public function test_kontak_yang_datang_sebelum_accepted_tak_disimpan_penjual(): void
    {
        $orderId = $this->submitAndIngest()->orderId;

        $this->service()->ingestContact(['order_id' => $orderId, 'contact' => $this->contact()->toArray()], 2000);

        $this->assertSame(0, OrderContact::query()->count());
    }

    public function test_kirim_tanpa_alamat_ditolak(): void
    {
        $request = $this->submitAndIngest();
        $orderId = $request->orderId;
        $accepted = $this->service()->accept($orderId, 70000, 15000, 'IDR', 99999, 'transfer', $this->sellerKey(), 2000);
        $this->service()->ingestAccepted($accepted->accepted_json);
        $this->app->make(OrderService::class)->reportPayment($orderId, 'TRX', 2000, 85000, null, $this->buyerKey(), 2000);
        $this->app->make(OrderService::class)->ingestPaymentReported(OrderRecords::require($orderId, 'buyer')->payment_reported_json);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/Belum ada alamat/');
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
    }

    public function test_kirim_tanpa_resi_diterima(): void
    {
        $orderId = $this->upToPaymentReported();

        $record = $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
        $shipment = Shipment::fromArray($record->fulfillment_json['shipment']);

        $this->assertNull($shipment->trackingRef);
        $this->assertSame(OrderStatus::Shipped->value, $record->status);
    }

    public function test_contact_hash_di_shipment_cocok_dengan_kontak_tersimpan(): void
    {
        $orderId = $this->upToPaymentReported();

        $record = $this->service()->ship($orderId, 'JNE', 'RESI-9', null, $this->sellerKey(), 2100);

        $this->assertSame($this->contact()->contactHash(), $record->fulfillment_json['shipment']['contact_hash']);
    }

    // --- PII ----------------------------------------------------------------

    public function test_tak_satu_pun_objek_bertanda_tangan_memuat_field_pii(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, 'JNE', 'RESI-9', null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);
        $this->service()->confirmReceived($orderId, 'catatan bebas', $this->buyerKey(), 2200);

        $buyer = OrderRecords::require($orderId, 'buyer');
        $seller = OrderRecords::require($orderId, 'seller');

        $objek = [
            'request' => $buyer->request_json,
            'accepted' => $buyer->accepted_json,
            'payment_reported' => $buyer->payment_reported_json,
            'shipment' => $seller->fulfillment_json['shipment'],
            'delivery' => $buyer->fulfillment_json['delivery'],
        ];

        $contact = $this->contact();
        $terlarang = [
            $contact->recipientName, $contact->phone, $contact->postalCode,
            $contact->notes, ...$contact->addressLines,
        ];

        foreach ($objek as $nama => $isi) {
            $json = json_encode($isi);
            foreach ($terlarang as $pii) {
                $this->assertStringNotContainsString((string) $pii, $json, "PII bocor di objek {$nama}.");
            }
        }
    }

    public function test_kontak_hanya_berjalan_lewat_mailbox_bertipe_kontak(): void
    {
        $this->upToPaymentReported();

        $contact = $this->contact();
        foreach ($this->sent as $pesan) {
            if ($pesan['type'] === MarketplaceOrderTopic::MSG_CONTACT) {
                continue;
            }
            $this->assertStringNotContainsString($contact->phone, json_encode($pesan['payload']), 'PII ikut pesan '.$pesan['type']);
        }

        $this->assertContains(MarketplaceOrderTopic::MSG_CONTACT, $this->sentTypes());
    }

    public function test_purge_menghapus_pii_tapi_menyisakan_hash_di_shipment(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, 'JNE', 'RESI-9', null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);
        $this->service()->confirmReceived($orderId, null, $this->buyerKey(), 2200);
        $this->service()->ingestReceived(OrderRecords::require($orderId, 'buyer')->fulfillment_json['delivery'], 2200);

        $baris = $this->contacts()->find($orderId, 'seller');
        $this->assertSame(ContactRetention::purgeAfter(2200), (int) $baris->purge_after);

        // Belum lewat masa simpan → tak ada yang dibuang.
        $this->assertSame(0, $this->contacts()->purgeExpired(2200 + ContactRetention::WINDOW_SECS - 1));
        $this->assertNotNull($this->contacts()->find($orderId, 'seller'));

        $dibuang = $this->contacts()->purgeExpired(2200 + ContactRetention::WINDOW_SECS + 1);

        $this->assertSame(2, $dibuang); // salinan pembeli & penjual
        $this->assertSame(0, OrderContact::query()->count());
        // Komitmennya tetap hidup — sengketa lama masih bisa dibuktikan.
        $this->assertSame(
            $this->contact()->contactHash(),
            OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment']['contact_hash']
        );
    }

    public function test_purge_paksa_satu_pesanan_tanpa_menunggu_masa_simpan(): void
    {
        $orderId = $this->upToPaymentReported();

        $this->assertSame(2, $this->contacts()->purgeOrder($orderId));
        $this->assertNull($this->contacts()->find($orderId, 'seller'));
    }

    // --- sengketa -----------------------------------------------------------

    public function test_sengketa_bisa_dibuka_setelah_dikirim_dan_tak_punya_jalan_keluar(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);

        $record = $this->service()->openDispute($orderId, 'buyer', DisputeNote::REASON_TIDAK_SAMPAI, 'sudah 3 minggu', $this->buyerKey(), 2300);

        $this->assertSame(OrderStatus::Disputed->value, $record->status);
        $mesin = OrderRecords::stateMachineFor($record);
        foreach (OrderStatus::cases() as $status) {
            $this->assertFalse($mesin->allows(OrderStatus::Disputed, $status), "Sengketa tak boleh punya jalan keluar ke {$status->value}.");
        }
    }

    public function test_sengketa_bisa_dibuka_setelah_barang_diterima(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);
        $this->service()->confirmReceived($orderId, null, $this->buyerKey(), 2200);

        // Barang sampai tapi tak sesuai — jalur ini WAJIB ada.
        $record = $this->service()->openDispute($orderId, 'buyer', DisputeNote::REASON_TIDAK_SESUAI, null, $this->buyerKey(), 2400);

        $this->assertSame(OrderStatus::Disputed->value, $record->status);
    }

    public function test_teks_keluhan_tak_ikut_objek_bertanda_tangan(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);

        $teks = 'penjualnya tidak membalas pesan sejak tanggal 3';
        $record = $this->service()->openDispute($orderId, 'buyer', DisputeNote::REASON_LAINNYA, $teks, $this->buyerKey(), 2300);

        $note = DisputeNote::fromArray($record->fulfillment_json['disputes'][0]);
        $this->assertSame(Canonical::sha256Hex($teks), $note->noteHash);
        $this->assertStringNotContainsString($teks, json_encode($note->toArray()));
    }

    public function test_lawan_menerima_sengketa_dan_boleh_menanggapi(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);

        $buyerRecord = $this->service()->openDispute($orderId, 'buyer', DisputeNote::REASON_TIDAK_SAMPAI, null, $this->buyerKey(), 2300);
        $this->service()->ingestDispute(['note' => $buyerRecord->fulfillment_json['disputes'][0]], 2300);

        $sellerRecord = OrderRecords::require($orderId, 'seller');
        $this->assertSame(OrderStatus::Disputed->value, $sellerRecord->status);

        $sellerRecord = $this->service()->respondToDispute($orderId, 'seller', DisputeNote::REASON_TIDAK_SAMPAI, 'sudah saya kirim', $this->sellerKey(), 2400);
        $this->assertCount(2, $sellerRecord->fulfillment_json['disputes']);
    }

    public function test_alasan_sengketa_tak_dikenal_ditolak(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/reason_code tak dikenal/');
        $this->service()->openDispute($orderId, 'seller', 'ngawur', null, $this->sellerKey(), 2300);
    }

    // --- idempotensi --------------------------------------------------------

    public function test_pesan_masuk_yang_diulang_tak_menggandakan_apa_pun(): void
    {
        $request = $this->submitAndIngest();
        $this->service()->ingestIncomingRequest($request->toArray());

        $this->assertSame(1, OrderRecord::query()->where('order_id', $request->orderId)->where('role', 'seller')->count());

        $orderId = $request->orderId;
        $accepted = $this->service()->accept($orderId, 70000, 15000, 'IDR', 99999, 'transfer', $this->sellerKey(), 2000);
        $this->service()->ingestAccepted($accepted->accepted_json);
        $this->service()->ingestAccepted($accepted->accepted_json); // ulangan

        $this->assertSame(OrderStatus::Accepted->value, OrderRecords::require($orderId, 'buyer')->status);
    }

    public function test_delivery_confirmation_ditandatangani_pembeli(): void
    {
        $orderId = $this->upToPaymentReported();
        $this->service()->ship($orderId, null, null, null, $this->sellerKey(), 2100);
        $this->service()->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], 2100);

        $record = $this->service()->confirmReceived($orderId, null, $this->buyerKey(), 2200);
        $confirmation = DeliveryConfirmation::fromArray($record->fulfillment_json['delivery']);

        $this->assertTrue($confirmation->signatureValidFor($confirmation->signature, $this->buyerKey()->publicKey()));
    }
}
