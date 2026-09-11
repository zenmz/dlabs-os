<?php

namespace Tests\Feature\Marketplace;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderService;
use App\Commerce\SigningKey;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Order\MarketplaceOrderService;
use App\Marketplace\Order\ShippingContact;
use App\Marketplace\Reputation\ReputationLimits;
use App\Marketplace\Reputation\ReputationScorer;
use App\Marketplace\Reputation\ReputationService;
use App\Marketplace\Reputation\TradeReceipt;
use App\Marketplace\Reputation\TradeReceiptVerifier;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\StoredListing;
use App\Marketplace\Store\Models\StoredTradeReceipt;
use App\Marketplace\Store\ReputationIngestPipeline;
use App\Marketplace\Store\ReputationStore;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use RuntimeException;
use Tests\TestCase;

/**
 * Reputasi (M4) — `TradeReceipt` dua-tanda-tangan & skor lokal berbobot jarak
 * sosial (38-reputation-and-trust-graph.md).
 *
 * Yang dikunci di sini bukan cuma "skor bisa dihitung", melainkan sifat-sifat yang
 * membuatnya tak bisa diborong: kesaksian wajib terikat transaksi yang berujung,
 * satu penyaksi satu kesaksian per transaksi, klaim sepihak berbobot NOL, dan
 * seribu identitas kolusi di luar trust graph tak menggerakkan angka yang dilihat
 * korban.
 */
class ReputationTest extends TestCase
{
    use RefreshDatabase;

    private const string SELLER = 'endpoint-penjual';

    private const string BUYER = 'endpoint-pembeli';

    private const int SELLER_SEED = 32;

    private const int BUYER_SEED = 31;

    /** @var array<int, array{endpoint_id: string, trusted: bool}> */
    private array $contacts = [];

    /** Node yang menjalankan test ini berperan sebagai PEMBELI kecuali diubah. */
    private string $self = self::BUYER;

    protected function setUp(): void
    {
        parent::setUp();

        $this->contacts = [
            ['endpoint_id' => self::SELLER, 'trusted' => false],
            ['endpoint_id' => self::BUYER, 'trusted' => false],
        ];

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('endpointId')->andReturnUsing(fn () => $this->self);
        $p2p->shouldReceive('listContacts')->andReturnUsing(fn () => $this->contacts);
        $p2p->shouldReceive('mailboxSend')->andReturnNull();
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true]);
        $this->app->instance(P2pService::class, $p2p);
    }

    // --- helper -------------------------------------------------------------

    private function seedHex(int $seed): string
    {
        return str_pad(dechex($seed), 64, '0', STR_PAD_LEFT);
    }

    private function key(int $seed): SigningKey
    {
        $seedHex = $this->seedHex($seed);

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

    private function pubkey(int $seed): string
    {
        return Canonical::keypairFromSeed($this->seedHex($seed))['public_hex'];
    }

    private function reputation(): ReputationService
    {
        return $this->app->make(ReputationService::class);
    }

    private function store(): ReputationStore
    {
        return $this->app->make(ReputationStore::class);
    }

    private function scorer(): ReputationScorer
    {
        return $this->app->make(ReputationScorer::class);
    }

    private function storeListing(): Listing
    {
        $unsigned = new Listing(
            networkId: DomainSeparation::NETWORK_ID,
            listingId: 'sapu-1',
            sellerSignerPubkey: $this->pubkey(self::SELLER_SEED),
            sellerEndpointId: self::SELLER,
            sellerEncryptionPubkey: str_repeat('ab', 32),
            title: 'Sapu ijuk', description: 'gagang kayu', category: 'rumah-tangga',
            currency: 'IDR', amountMinor: 35000, shippingRegions: ['jawa-barat'],
            shippingNote: null, media: [], stockHint: Listing::STOCK_AVAILABLE,
            status: Listing::STATUS_ACTIVE, listingVersion: 1, publishedAt: 1000,
        );
        $listing = $unsigned->withSignature($unsigned->signWith($this->seedHex(self::SELLER_SEED)));
        StoredListing::fromListing($listing)->save();

        return $listing;
    }

    /** Jalankan pesanan barang fisik sampai `received` di kedua peran. */
    private function orderSampaiSelesai(int $now = 2000): string
    {
        $this->storeListing();
        $orders = $this->app->make(MarketplaceOrderService::class);

        $record = $orders->submitFromListing(
            'sapu-1', 1, 'jawa-barat', new BuyerReplyAddress(self::BUYER, str_repeat('cc', 32), 99999),
            null, $this->key(self::BUYER_SEED), $now
        );
        $orderId = $record->order_id;

        $orders->ingestIncomingRequest($record->request_json);
        $accepted = $orders->accept($orderId, 35000, 10000, 'IDR', $now + 86400, 'transfer', $this->key(self::SELLER_SEED), $now);
        $orders->ingestAccepted($accepted->accepted_json);

        $orders->sendContact($orderId, new ShippingContact('Budi', '0812', ['Jl. A']), $now);
        $orders->ingestContact(['order_id' => $orderId, 'contact' => (new ShippingContact('Budi', '0812', ['Jl. A']))->toArray()], $now);

        $this->app->make(OrderService::class)->reportPayment($orderId, 'TRX', $now, 45000, null, $this->key(self::BUYER_SEED), $now);
        $this->app->make(OrderService::class)->ingestPaymentReported(OrderRecords::require($orderId, 'buyer')->payment_reported_json);

        $orders->ship($orderId, null, null, null, $this->key(self::SELLER_SEED), $now + 100);
        $orders->ingestShipped(OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], $now + 100);
        $orders->confirmReceived($orderId, null, $this->key(self::BUYER_SEED), $now + 200);
        $orders->ingestReceived(OrderRecords::require($orderId, 'buyer')->fulfillment_json['delivery'], $now + 200);

        return $orderId;
    }

    /**
     * Kesaksian sintetis dari penyaksi mana pun — dipakai menguji pembobotan tanpa
     * harus menjalankan order lengkap untuk tiap penyaksi.
     */
    private function receiptDari(
        string $witness,
        int $witnessSeed,
        string $outcome = TradeReceipt::OUTCOME_COMPLETED,
        ?int $rating = 5,
        bool $countersigned = true,
        string $orderId = 'order-sintetis',
        string $subject = self::SELLER,
    ): TradeReceipt {
        $receipt = new TradeReceipt(
            networkId: DomainSeparation::NETWORK_ID,
            receiptId: 'r-'.$witness.'-'.$orderId,
            orderRefHash: TradeReceipt::orderRefHash($orderId),
            witnessEndpointId: $witness,
            witnessSignerPubkey: $this->pubkey($witnessSeed),
            subjectEndpointId: $subject,
            subjectSignerPubkey: $this->pubkey(self::SELLER_SEED),
            role: 'buyer',
            outcome: $outcome,
            rating: $rating,
            noteHash: null,
            completedAt: 2000,
        );
        $signed = $receipt->withSignature($receipt->signWith($this->seedHex($witnessSeed)));

        return $countersigned
            ? $signed->withCounterSignature($signed->signWith($this->seedHex(self::SELLER_SEED)))
            : $signed;
    }

    private function simpan(TradeReceipt $receipt, int $now = 2000): void
    {
        $this->app->make(MerchantSubscriptions::class)->follow($receipt->subjectEndpointId, null, $now);
        $result = $this->app->make(ReputationIngestPipeline::class)->ingest($receipt, $now);
        $this->assertNotSame('invalid', $result->outcome->value, $result->reason ?? '');
    }

    // --- penerbitan ---------------------------------------------------------

    public function test_kesaksian_hanya_untuk_pesanan_yang_sudah_berujung(): void
    {
        $this->storeListing();
        $record = $this->app->make(MarketplaceOrderService::class)->submitFromListing(
            'sapu-1', 1, 'jawa-barat', new BuyerReplyAddress(self::BUYER, str_repeat('cc', 32), 99999),
            null, $this->key(self::BUYER_SEED), 2000
        );

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/belum berujung/');
        $this->reputation()->issue($record->order_id, TradeReceipt::OUTCOME_COMPLETED, 5, null, $this->key(self::BUYER_SEED), 2500);
    }

    public function test_penyaksi_hanya_boleh_satu_kesaksian_per_transaksi(): void
    {
        $orderId = $this->orderSampaiSelesai();
        $this->reputation()->issue($orderId, TradeReceipt::OUTCOME_COMPLETED, 5, null, $this->key(self::BUYER_SEED), 2500);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/sudah menerbitkan kesaksian/');
        $this->reputation()->issue($orderId, TradeReceipt::OUTCOME_COMPLETED, 1, null, $this->key(self::BUYER_SEED), 2600);
    }

    public function test_kesaksian_terbit_sepihak_dan_menandai_pesanan(): void
    {
        $orderId = $this->orderSampaiSelesai();

        $receipt = $this->reputation()->issue($orderId, TradeReceipt::OUTCOME_COMPLETED, 5, 'mantap', $this->key(self::BUYER_SEED), 2500);

        $this->assertFalse($receipt->isCountersigned());
        $this->assertSame(self::SELLER, $receipt->subjectEndpointId);
        $this->assertSame($this->pubkey(self::SELLER_SEED), $receipt->subjectSignerPubkey);
        $this->assertSame(2500, OrderRecords::require($orderId, 'buyer')->receipt_issued_at);
        // Teks ulasan tak pernah ikut objek.
        $this->assertSame(Canonical::sha256Hex('mantap'), $receipt->noteHash);
        $this->assertStringNotContainsString('mantap', json_encode($receipt->toArray()));
    }

    public function test_countersign_melengkapi_baris_yang_sama_bukan_membuat_objek_baru(): void
    {
        $orderId = $this->orderSampaiSelesai();
        $receipt = $this->reputation()->issue($orderId, TradeReceipt::OUTCOME_COMPLETED, 5, null, $this->key(self::BUYER_SEED), 2500);

        $countersigned = $this->reputation()->countersign($receipt->receiptId, $this->key(self::SELLER_SEED), 2600);

        $this->assertTrue($countersigned->isCountersigned());
        $this->assertSame($receipt->contentHash(), $countersigned->contentHash());
        $this->assertSame(1, StoredTradeReceipt::query()->count());
        $this->assertTrue($this->store()->byReceiptId($receipt->receiptId)->has_countersignature);
    }

    public function test_countersign_oleh_key_lain_ditolak(): void
    {
        $orderId = $this->orderSampaiSelesai();
        $receipt = $this->reputation()->issue($orderId, TradeReceipt::OUTCOME_COMPLETED, 5, null, $this->key(self::BUYER_SEED), 2500);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/bukan tentangmu/');
        $this->reputation()->countersign($receipt->receiptId, $this->key(77), 2600);
    }

    public function test_isi_kesaksian_yang_diubah_setelah_ditandatangani_gagal_verifikasi(): void
    {
        $asli = $this->receiptDari('penyaksi-x', 41, rating: 5, countersigned: false);
        $palsu = new TradeReceipt(
            networkId: $asli->networkId, receiptId: $asli->receiptId, orderRefHash: $asli->orderRefHash,
            witnessEndpointId: $asli->witnessEndpointId, witnessSignerPubkey: $asli->witnessSignerPubkey,
            subjectEndpointId: $asli->subjectEndpointId, subjectSignerPubkey: $asli->subjectSignerPubkey,
            role: $asli->role, outcome: $asli->outcome,
            rating: 1, // diturunkan diam-diam
            noteHash: $asli->noteHash, completedAt: $asli->completedAt, signature: $asli->signature,
        );

        $this->assertFalse($this->app->make(TradeReceiptVerifier::class)->verify($palsu)->valid);
    }

    public function test_menilai_diri_sendiri_ditolak(): void
    {
        $receipt = new TradeReceipt(
            networkId: DomainSeparation::NETWORK_ID, receiptId: 'r-self',
            orderRefHash: TradeReceipt::orderRefHash('o-1'),
            witnessEndpointId: self::SELLER, witnessSignerPubkey: $this->pubkey(self::SELLER_SEED),
            subjectEndpointId: self::SELLER, subjectSignerPubkey: $this->pubkey(self::SELLER_SEED),
            role: 'seller', outcome: TradeReceipt::OUTCOME_COMPLETED, rating: 5,
            noteHash: null, completedAt: 2000,
        );
        $signed = $receipt->withSignature($receipt->signWith($this->seedHex(self::SELLER_SEED)));

        $this->assertFalse($this->app->make(TradeReceiptVerifier::class)->verify($signed)->valid);
    }

    // --- skor ---------------------------------------------------------------

    public function test_klaim_sepihak_disimpan_tapi_berbobot_nol(): void
    {
        $this->simpan($this->receiptDari('penyaksi-a', 41, rating: 5, countersigned: false));

        $score = $this->scorer()->scoreFor(self::SELLER, 3000);

        $this->assertSame(1, StoredTradeReceipt::query()->count());
        $this->assertFalse($score->hasScore(), 'Klaim sepihak tak boleh membentuk skor.');
        $this->assertSame(1, $score->claims);
        $this->assertSame(1.0, $score->rankFactor(), 'Tanpa skor, peringkat tak boleh terpengaruh.');
    }

    public function test_klaim_yang_tak_ditanggapi_terbaca_menggantung(): void
    {
        $this->simpan($this->receiptDari('penyaksi-a', 41, countersigned: false));

        $sebelum = $this->scorer()->scoreFor(self::SELLER, 2000 + ReputationLimits::COUNTERSIGN_GRACE_SECS - 1);
        $sesudah = $this->scorer()->scoreFor(self::SELLER, 2000 + ReputationLimits::COUNTERSIGN_GRACE_SECS + 1);

        $this->assertSame(0, $sebelum->unanswered);
        $this->assertSame(1, $sesudah->unanswered);
        // Menggantung TIDAK menurunkan skor siapa pun — ia cuma tak disembunyikan.
        $this->assertFalse($sesudah->hasScore());
    }

    public function test_kesaksian_penuh_dari_kontak_tepercaya_membentuk_skor(): void
    {
        $this->contacts[] = ['endpoint_id' => 'penyaksi-a', 'trusted' => true];
        $this->simpan($this->receiptDari('penyaksi-a', 41, rating: 5));

        $score = $this->scorer()->scoreFor(self::SELLER, 3000);

        $this->assertSame(1.0, $score->score);
        $this->assertSame(1, $score->full);
        $this->assertGreaterThan(1.0, $score->rankFactor());
    }

    public function test_disputed_menurunkan_skor_cancelled_netral(): void
    {
        $this->contacts[] = ['endpoint_id' => 'penyaksi-a', 'trusted' => true];
        $this->simpan($this->receiptDari('penyaksi-a', 41, TradeReceipt::OUTCOME_DISPUTED, null, orderId: 'o-d'));
        $this->assertSame(-1.0, $this->scorer()->scoreFor(self::SELLER, 3000)->score);

        StoredTradeReceipt::query()->delete();
        $this->simpan($this->receiptDari('penyaksi-a', 41, TradeReceipt::OUTCOME_CANCELLED, null, orderId: 'o-c'));
        $this->assertSame(0.0, $this->scorer()->scoreFor(self::SELLER, 3000)->score);
    }

    public function test_sybil_seribu_identitas_di_luar_trust_graph_tak_menggerakkan_skor(): void
    {
        // Satu kesaksian jujur dari kontak tepercaya…
        $this->contacts[] = ['endpoint_id' => 'penyaksi-jujur', 'trusted' => true];
        $this->simpan($this->receiptDari('penyaksi-jujur', 41, rating: 1, orderId: 'o-jujur'));
        $skorJujur = $this->scorer()->scoreFor(self::SELLER, 3000)->score;

        // …lalu 1.000 identitas kolusi yang TAK terhubung ke jaringan korban.
        for ($i = 0; $i < 1000; $i++) {
            $this->simpan($this->receiptDari("sybil-{$i}", 100 + ($i % 50), rating: 5, orderId: "o-sybil-{$i}"));
        }

        $skorSetelah = $this->scorer()->scoreFor(self::SELLER, 3000)->score;

        $this->assertSame(-1.0, $skorJujur);
        // Angkanya bergeser sedikit (orang asing tak dianggap tak ada), tapi tetap
        // jelas negatif — kolusi tak bisa membalikkan penilaian jaringan sendiri,
        // berapa pun jumlah identitasnya.
        $this->assertLessThan(0.0, $skorSetelah, 'Kolusi di luar trust graph tak boleh membalikkan skor.');
        $this->assertLessThan(-0.3, $skorSetelah, 'Sumbangan orang asing harus dibatasi SECARA TOTAL, bukan per-orang.');
    }

    public function test_saturasi_meredam_penyaksi_yang_sama(): void
    {
        $this->contacts[] = ['endpoint_id' => 'penyaksi-a', 'trusted' => true];
        $this->contacts[] = ['endpoint_id' => 'penyaksi-b', 'trusted' => true];

        // A bersaksi buruk berkali-kali (bakar reputasi), B sekali dengan baik.
        for ($i = 0; $i < 8; $i++) {
            $this->simpan($this->receiptDari('penyaksi-a', 41, rating: 1, orderId: "o-a-{$i}"));
        }
        $this->simpan($this->receiptDari('penyaksi-b', 42, rating: 5, orderId: 'o-b'));

        $score = $this->scorer()->scoreFor(self::SELLER, 3000);

        // Tanpa saturasi, 8 lawan 1 akan menenggelamkan B sepenuhnya (skor ≈ -0.78).
        $tanpaSaturasi = (8 * -1.0 + 1 * 1.0) / 9;
        $this->assertGreaterThan($tanpaSaturasi, $score->score);
    }

    // --- ingest & gerbang ---------------------------------------------------

    public function test_kesaksian_antar_orang_asing_tak_disimpan(): void
    {
        // Tak mengikuti siapa pun, dan node ini bukan pihak mana pun.
        $result = $this->app->make(ReputationIngestPipeline::class)
            ->ingest($this->receiptDari('penyaksi-asing', 41, subject: 'penjual-asing'), 2000);

        $this->assertSame('invalid', $result->outcome->value);
        $this->assertStringContainsString('tak berhubungan', $result->reason);
        $this->assertSame(0, StoredTradeReceipt::query()->count());
    }

    public function test_penyaksi_yang_sama_tak_bisa_bersaksi_dua_kali_atas_satu_transaksi(): void
    {
        $this->simpan($this->receiptDari('penyaksi-a', 41, rating: 5, orderId: 'o-1'));

        // Receipt kedua: transaksi sama, penyaksi sama, receipt_id berbeda.
        $kedua = new TradeReceipt(
            networkId: DomainSeparation::NETWORK_ID, receiptId: 'r-lain',
            orderRefHash: TradeReceipt::orderRefHash('o-1'),
            witnessEndpointId: 'penyaksi-a', witnessSignerPubkey: $this->pubkey(41),
            subjectEndpointId: self::SELLER, subjectSignerPubkey: $this->pubkey(self::SELLER_SEED),
            role: 'buyer', outcome: TradeReceipt::OUTCOME_COMPLETED, rating: 5,
            noteHash: null, completedAt: 2100,
        );
        $signed = $kedua->withSignature($kedua->signWith($this->seedHex(41)));

        $result = $this->app->make(ReputationIngestPipeline::class)->ingest($signed, 2100);

        $this->assertSame('invalid', $result->outcome->value);
        $this->assertSame(1, StoredTradeReceipt::query()->count());
    }

    public function test_pengakuan_yang_menyusul_melengkapi_baris_yang_sudah_ada(): void
    {
        $sepihak = $this->receiptDari('penyaksi-a', 41, countersigned: false, orderId: 'o-1');
        $this->simpan($sepihak, 2000);
        $this->assertFalse($this->store()->byContentHash($sepihak->contentHash())->has_countersignature);

        $penuh = $sepihak->withCounterSignature($sepihak->signWith($this->seedHex(self::SELLER_SEED)));
        $this->app->make(ReputationIngestPipeline::class)->ingest($penuh, 2100);

        $this->assertSame(1, StoredTradeReceipt::query()->count());
        $row = $this->store()->byContentHash($sepihak->contentHash());
        $this->assertTrue($row->has_countersignature);
        $this->assertNull($row->awaiting_since);
    }
}
