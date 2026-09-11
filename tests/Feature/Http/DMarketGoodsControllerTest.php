<?php

namespace Tests\Feature\Http;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderService;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Marketplace\Order\ContactStore;
use App\Marketplace\Order\MarketplaceOrderService;
use App\Marketplace\Reputation\TradeReceipt;
use App\Marketplace\Store\ReputationStore;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\TestCase;

/**
 * Bagian **Barang** DMarket lewat HTTP — glue UI ke mesin M1–M4.
 *
 * Yang paling dijaga di sini adalah hal yang gampang bocor begitu CLI diterjemahkan
 * ke layar: **alamat tak boleh muncul cuma karena seseorang membuka halaman**, dan
 * aksi yang tak legal menurut state machine tak boleh bisa dipaksa lewat request.
 */
class DMarketGoodsControllerTest extends TestCase
{
    use RefreshDatabase;

    private const string SELF = 'endpoint-node-ini';

    private const string LAWAN = 'endpoint-lawan';

    private const string MERCHANT_PASSPHRASE = 'merchant-http-test-passphrase-2026';

    private const string BUYER_PASSPHRASE = 'buyer-http-test-passphrase-2026';

    protected function setUp(): void
    {
        parent::setUp();

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('endpointId')->andReturn(self::SELF);
        $p2p->shouldReceive('listContacts')->andReturn([
            ['endpoint_id' => self::SELF, 'enc_pubkey' => str_repeat('cc', 32), 'trusted' => false],
            ['endpoint_id' => self::LAWAN, 'enc_pubkey' => str_repeat('dd', 32), 'trusted' => false],
        ]);
        $p2p->shouldReceive('onlinePeers')->andReturn([self::LAWAN]);
        $p2p->shouldReceive('mailboxSend')->andReturnNull();
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true]);
        $this->app->instance(P2pService::class, $p2p);

        foreach ([KeyEnvelope::ROLE_MERCHANT => self::MERCHANT_PASSPHRASE, KeyEnvelope::ROLE_BUYER => self::BUYER_PASSPHRASE] as $role => $passphrase) {
            $vault = new HotKeyVault(
                $role, 'dlabsos-production-v1', KeyVaultPaths::envelope($role),
                MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
            );
            if (! $vault->exists()) {
                $vault->generate($passphrase);
            }
        }
    }

    protected function tearDown(): void
    {
        foreach ([KeyEnvelope::ROLE_MERCHANT, KeyEnvelope::ROLE_BUYER] as $role) {
            @unlink(KeyVaultPaths::envelope($role));
            @unlink(KeyVaultPaths::attempts($role));
        }

        parent::tearDown();
    }

    private function publishListing(array $overrides = []): array
    {
        return $this->postJson('/api/plugins/dmarket/goods/listings', [
            'title' => 'Sapu ijuk',
            'description' => 'gagang kayu',
            'category' => 'rumah-tangga',
            'currency' => 'IDR',
            'amount_minor' => 35000,
            'shipping_regions' => ['jawa-barat'],
            'stock_hint' => 'available',
            'listing_id' => 'sapu-http',
            'passphrase' => self::MERCHANT_PASSPHRASE,
            ...$overrides,
        ])->json();
    }

    /** Pesanan masuk dari lawan (peran node ini: penjual), sampai siap dikirim. */
    private function pesananMasukSampaiBayar(): string
    {
        $this->publishListing();

        // Node ini juga jadi pembeli supaya seluruh alur bisa dijalankan satu proses;
        // di produksi kedua peran ada di mesin berbeda.
        $submit = $this->postJson('/api/plugins/dmarket/goods/orders', [
            'listing_id' => 'sapu-http',
            'quantity' => 1,
            'shipping_region' => 'jawa-barat',
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertCreated()->json();

        $orderId = $submit['order_id'];
        $this->app->make(MarketplaceOrderService::class)->ingestIncomingRequest(
            OrderRecords::require($orderId, 'buyer')->request_json
        );

        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/accept", [
            'item_minor' => 35000, 'shipping_minor' => 10000, 'currency' => 'IDR',
            'payment_deadline_days' => 3, 'payment_instructions' => 'transfer BCA',
            'passphrase' => self::MERCHANT_PASSPHRASE,
        ])->assertOk();

        $this->app->make(MarketplaceOrderService::class)->ingestAccepted(
            OrderRecords::require($orderId, 'seller')->accepted_json
        );

        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/contact", [
            'recipient_name' => 'Budi Santoso', 'phone' => '081234567890',
            'address_lines' => ['Jl. Merdeka 17'], 'postal_code' => '40521',
        ])->assertOk();

        $this->app->make(MarketplaceOrderService::class)->ingestContact([
            'order_id' => $orderId,
            'contact' => ['recipient_name' => 'Budi Santoso', 'phone' => '081234567890', 'address_lines' => ['Jl. Merdeka 17'], 'postal_code' => '40521', 'notes' => null],
        ], time());

        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/report-payment", [
            'transfer_reference' => 'TRX-1', 'amount_claimed' => 45000, 'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertOk();

        $this->app->make(OrderService::class)->ingestPaymentReported(
            OrderRecords::require($orderId, 'buyer')->payment_reported_json
        );

        return $orderId;
    }

    /** Kesaksian dari penyaksi lain TENTANG node ini — dipakai menguji tampilan daftar & skor. */
    private function receiptSintetis(bool $countersigned, string $orderId): TradeReceipt
    {
        $witnessSeed = str_pad(dechex(71), 64, '0', STR_PAD_LEFT);
        $subjectSeed = str_pad(dechex(72), 64, '0', STR_PAD_LEFT);

        $receipt = new TradeReceipt(
            networkId: DomainSeparation::NETWORK_ID,
            receiptId: 'r-'.$orderId,
            orderRefHash: TradeReceipt::orderRefHash($orderId),
            witnessEndpointId: self::LAWAN,
            witnessSignerPubkey: Canonical::keypairFromSeed($witnessSeed)['public_hex'],
            subjectEndpointId: self::SELF,
            subjectSignerPubkey: Canonical::keypairFromSeed($subjectSeed)['public_hex'],
            role: 'buyer',
            outcome: TradeReceipt::OUTCOME_COMPLETED,
            rating: 5,
            noteHash: null,
            completedAt: time(),
        );
        $signed = $receipt->withSignature($receipt->signWith($witnessSeed));

        return $countersigned ? $signed->withCounterSignature($signed->signWith($subjectSeed)) : $signed;
    }

    // --- katalog ------------------------------------------------------------

    public function test_publish_listing_dan_tampil_di_daftar(): void
    {
        $listing = $this->publishListing();

        $this->assertSame('sapu-http', $listing['listing_id']);
        $this->assertTrue($listing['self_signed'], 'UI wajib tahu listing ini self-signed, bukan bercert.');
        $this->assertTrue($listing['is_mine']);

        $daftar = $this->getJson('/api/plugins/dmarket/goods/listings')->assertOk()->json();
        $this->assertCount(1, $daftar['listings']);
        $this->assertSame(self::SELF, $daftar['self_endpoint_id']);
    }

    public function test_publish_dengan_passphrase_salah_tak_menghasilkan_objek(): void
    {
        $this->postJson('/api/plugins/dmarket/goods/listings', [
            'title' => 'Sapu', 'category' => 'rumah-tangga', 'currency' => 'IDR',
            'amount_minor' => 1000, 'stock_hint' => 'available',
            'passphrase' => 'passphrase-yang-salah-sekali',
        ])->assertStatus(422);

        $this->assertSame([], $this->getJson('/api/plugins/dmarket/goods/listings')->json('listings'));
    }

    public function test_pencarian_selalu_membawa_peringatan_tak_lengkap(): void
    {
        $mulai = $this->postJson('/api/plugins/dmarket/goods/search', ['terms' => 'sapu'])
            ->assertStatus(202)->json();

        $this->assertStringContainsString('TIDAK PERNAH LENGKAP', $mulai['notice']['incomplete']);
        $this->assertStringContainsString('tidak privat', $mulai['notice']['privacy']);

        $hasil = $this->getJson("/api/plugins/dmarket/goods/search/{$mulai['query_id']}")->assertOk()->json();
        $this->assertStringContainsString('TIDAK PERNAH LENGKAP', $hasil['notice']['incomplete']);
    }

    public function test_listing_membawa_skor_penjual_beserta_peringatannya(): void
    {
        $listing = $this->publishListing();

        $this->assertNull($listing['seller_reputation']['score'], 'Penjual baru belum punya skor.');
        $this->assertStringContainsString('BUKAN jaminan', $listing['seller_reputation']['caveat']);
    }

    // --- PII ----------------------------------------------------------------

    public function test_alamat_tak_pernah_ikut_daftar_pesanan(): void
    {
        $this->pesananMasukSampaiBayar();

        $body = $this->getJson('/api/plugins/dmarket/goods/orders')->assertOk()->json();

        $this->assertStringNotContainsString('081234567890', json_encode($body));
        $this->assertStringNotContainsString('Merdeka', json_encode($body));
        foreach ($body['orders'] as $order) {
            $this->assertTrue($order['contact']['present']);
            $this->assertNull($order['contact']['details'], 'Alamat tak boleh ikut daftar.');
            $this->assertNotNull($order['contact']['hash']);
        }
    }

    public function test_alamat_hanya_keluar_kalau_diminta_eksplisit(): void
    {
        $orderId = $this->pesananMasukSampaiBayar();

        $tanpa = $this->getJson("/api/plugins/dmarket/goods/orders/{$orderId}")->assertOk()->json();
        $this->assertNull($tanpa['order']['contact']['details']);

        $dengan = $this->getJson("/api/plugins/dmarket/goods/orders/{$orderId}?reveal_contact=1")->assertOk()->json();
        $this->assertSame('Budi Santoso', $dengan['order']['contact']['details']['recipient_name']);
    }

    public function test_layar_pesanan_membawa_peringatan_wajib(): void
    {
        $this->pesananMasukSampaiBayar();

        $notices = $this->getJson('/api/plugins/dmarket/goods/orders')->assertOk()->json('notices');

        $this->assertStringContainsString('membayar lebih dulu menanggung risiko penuh', $notices['payment_risk']);
        $this->assertStringContainsString('DICATAT, bukan diputus', $notices['dispute']);
        $this->assertStringContainsString('tak bisa ditarik kembali', $notices['pii']);
    }

    // --- state machine ------------------------------------------------------

    public function test_kirim_alamat_sebelum_diterima_penjual_ditolak(): void
    {
        $this->publishListing();
        $orderId = $this->postJson('/api/plugins/dmarket/goods/orders', [
            'listing_id' => 'sapu-http', 'quantity' => 1, 'shipping_region' => 'jawa-barat',
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertCreated()->json('order_id');

        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/contact", [
            'recipient_name' => 'Budi', 'phone' => '0812', 'address_lines' => ['Jl. A'],
        ])->assertStatus(422);
    }

    public function test_penjual_tak_bisa_menyatakan_barangnya_diterima(): void
    {
        $orderId = $this->pesananMasukSampaiBayar();
        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/ship", [
            'carrier' => 'JNE', 'tracking_ref' => 'RESI-1', 'passphrase' => self::MERCHANT_PASSPHRASE,
        ])->assertOk();

        // Hapus baris pembeli supaya request "received" hanya bisa datang dari peran penjual.
        OrderRecord::query()->where('order_id', $orderId)->where('role', 'buyer')->delete();

        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/received", [
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertStatus(422);
    }

    public function test_aksi_yang_legal_ikut_dikirim_supaya_ui_tak_menebak(): void
    {
        $orderId = $this->pesananMasukSampaiBayar();

        $orders = collect($this->getJson('/api/plugins/dmarket/goods/orders')->json('orders'))
            ->keyBy('role');

        $this->assertTrue($orders['seller']['allowed']['ship']);
        $this->assertFalse($orders['seller']['allowed']['received'], 'Penjual tak pernah boleh mengonfirmasi penerimaan.');
        $this->assertFalse($orders['buyer']['allowed']['accept']);
    }

    // --- reputasi -----------------------------------------------------------

    public function test_kesaksian_atas_transaksi_dengan_diri_sendiri_ditolak(): void
    {
        // Di test ini pembeli & penjual kebetulan node yang sama (satu proses), jadi
        // kesaksiannya akan menilai diri sendiri — jalur termurah mengarang reputasi,
        // dan memang ditutup verifier.
        $orderId = $this->pesananMasukSampaiBayar();
        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/ship", ['passphrase' => self::MERCHANT_PASSPHRASE])->assertOk();
        $this->app->make(MarketplaceOrderService::class)->ingestShipped(
            OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], time()
        );
        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/received", ['passphrase' => self::BUYER_PASSPHRASE])->assertOk();

        $this->postJson('/api/plugins/dmarket/goods/receipts', [
            'order_id' => $orderId, 'outcome' => 'completed', 'rating' => 5,
            'as' => 'buyer', 'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertStatus(422);
    }

    public function test_daftar_kesaksian_membedakan_klaim_dari_yang_diakui(): void
    {
        $sepihak = $this->receiptSintetis(countersigned: false, orderId: 'o-klaim');
        $penuh = $this->receiptSintetis(countersigned: true, orderId: 'o-penuh');

        $this->app->make(ReputationStore::class)->put($sepihak, time(), time());
        $this->app->make(ReputationStore::class)->put($penuh, time());

        $receipts = collect($this->getJson('/api/plugins/dmarket/goods/receipts?subject='.self::SELF)->assertOk()->json('receipts'))
            ->keyBy('receipt_id');

        $this->assertSame('klaim', $receipts[$sepihak->receiptId]['status']);
        $this->assertFalse($receipts[$sepihak->receiptId]['counts_toward_score']);
        $this->assertSame('penuh', $receipts[$penuh->receiptId]['status']);
        $this->assertTrue($receipts[$penuh->receiptId]['about_me']);

        // Hanya yang diakui kedua pihak yang membentuk skor.
        $skor = $this->getJson('/api/plugins/dmarket/goods/reputation/'.self::SELF)->assertOk()->json();
        $this->assertSame(1, $skor['full']);
        $this->assertSame(1, $skor['claims']);
    }

    public function test_skor_tanpa_kesaksian_dinyatakan_bukan_tanda_buruk(): void
    {
        $body = $this->getJson('/api/plugins/dmarket/goods/reputation/'.self::LAWAN)->assertOk()->json();

        $this->assertFalse($body['has_score']);
        $this->assertStringContainsString('BUKAN tanda buruk', $body['absence_is_not_bad']);
        $this->assertStringContainsString('menurut jaringanmu', $body['caveat']);
    }

    public function test_kontak_tersimpan_punya_jadwal_purge_setelah_pesanan_berujung(): void
    {
        $orderId = $this->pesananMasukSampaiBayar();
        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/ship", ['passphrase' => self::MERCHANT_PASSPHRASE])->assertOk();
        $this->app->make(MarketplaceOrderService::class)->ingestShipped(
            OrderRecords::require($orderId, 'seller')->fulfillment_json['shipment'], time()
        );
        $this->postJson("/api/plugins/dmarket/goods/orders/{$orderId}/received", ['passphrase' => self::BUYER_PASSPHRASE])->assertOk();

        $this->assertNotNull($this->app->make(ContactStore::class)->find($orderId, 'buyer')->purge_after);
    }
}
