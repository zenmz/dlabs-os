<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Commerce\Order\Models\OrderRecord;
use App\KeyVault\FailedAttemptTracker;
use App\KeyVault\HotKeyVault;
use App\KeyVault\KeyEnvelope;
use App\KeyVault\MachineId\MachineIdResolver;
use App\KeyVault\Support\KeyVaultPaths;
use App\Licensing\Capability;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\VendorOffer;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * DMarketBuyerController — HTTP glue Buyer → MarketStore/OrderService (WS2).
 * Scope tak lagi terkunci `dlabsos-core` sejak gate G7b: katalog & lisensi
 * menampilkan semua produk yang lolos verifikasi, termasuk `plugin:{slug}` premium.
 */
class DMarketBuyerControllerTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string SELLER_CERT_ID = 'seller-buyer-http';

    private const int SELLER_HOLDER_SEED = 40;

    private const int SELLER_ENDPOINT_HOLDER_SEED = 41;

    private const string BUYER_ENDPOINT = 'buyer-endpoint-http';

    private const string BUYER_PASSPHRASE = 'buyer-http-test-passphrase-2026';

    private string $sellerEndpointId;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $this->sellerEndpointId = $this->keypair(self::SELLER_ENDPOINT_HOLDER_SEED)['public_hex'];

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('daemonBase')->andReturn('http://daemon.test');
        $p2p->shouldReceive('listContacts')->andReturn([
            ['endpoint_id' => $this->sellerEndpointId],
            ['endpoint_id' => self::BUYER_ENDPOINT, 'enc_pubkey' => str_repeat('cc', 32)],
        ]);
        $p2p->shouldReceive('mailboxSend')->andReturnNull();
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);

        Http::fake(['http://daemon.test/identity' => Http::response(['endpoint_id' => self::BUYER_ENDPOINT])]);

        $vault = new HotKeyVault(
            KeyEnvelope::ROLE_BUYER, 'dlabsos-production-v1', KeyVaultPaths::envelope(KeyEnvelope::ROLE_BUYER),
            MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts(KeyEnvelope::ROLE_BUYER)),
        );
        if (! $vault->exists()) {
            $vault->generate(self::BUYER_PASSPHRASE);
        }
    }

    protected function tearDown(): void
    {
        @unlink(KeyVaultPaths::envelope(KeyEnvelope::ROLE_BUYER));
        @unlink(KeyVaultPaths::attempts(KeyEnvelope::ROLE_BUYER));

        parent::tearDown();
    }

    private function ensureSellerCertReady(): void
    {
        $cert = $this->operationalCert(self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, [
            Capability::LicenseIssue->value, Capability::LicenseRenew->value, Capability::CatalogPublish->value,
        ], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.self::SELLER_CERT_ID, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);

        // Duplicate diterima: helper ini boleh dipanggil beberapa kali dalam satu test
        // (mis. mempublikasikan dua produk), dan cert yang sama memang cuma sekali masuk.
        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertContains($result->outcome, [IngestOutcome::Valid, IngestOutcome::Duplicate], $result->reason ?? '');
    }

    private function publishOffer(string $offerId = 'offer-buyer-http', string $productId = 'dlabsos-core'): VendorOffer
    {
        $this->ensureSellerCertReady();
        $pipeline = $this->app->make(CatalogIngestPipeline::class);

        $product = $this->productDefinition($productId, self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED);
        $productResult = $pipeline->ingestProduct($product, now: 1000);
        $this->assertContains($productResult->outcome, [IngestOutcome::Valid, IngestOutcome::Duplicate], $productResult->reason ?? '');

        $binding = $this->signerEndpointBinding("binding-{$offerId}", self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, self::SELLER_ENDPOINT_HOLDER_SEED, str_repeat('ee', 32));
        // validUntil WAJIB jauh di depan waktu NYATA (controller pakai time() asli,
        // bukan `now` fixture 1000 di atas) -- offersForProduct() re-cek jendela valid_from/valid_until.
        $offer = $this->vendorOffer($offerId, self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, $binding, $productId, validUntil: 9999999999);
        $offerResult = $pipeline->ingestOffer($offer, $binding, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $offerResult->outcome, $offerResult->reason ?? '');

        return $offer;
    }

    public function test_catalog_menampilkan_produk_dan_offer_terverifikasi(): void
    {
        $offer = $this->publishOffer();

        $res = $this->getJson('/api/plugins/dmarket/catalog')->assertOk()->json();

        $this->assertSame('dlabsos-core', $res['product']['product_id']);
        $this->assertTrue($res['product_verified']);
        $this->assertCount(1, $res['offers']);
        $this->assertSame($offer->offerHash(), $res['offers'][0]['offer_hash']);
    }

    public function test_catalog_menampilkan_produk_premium_selain_aktivasi_os(): void
    {
        $core = $this->publishOffer('offer-core-http');
        $premium = $this->publishOffer('offer-premium-http', 'plugin:dhalo');

        $res = $this->getJson('/api/plugins/dmarket/catalog')->assertOk()->json();

        $byProduct = collect($res['products'])->keyBy(fn (array $e) => $e['product']['product_id']);
        $this->assertCount(2, $byProduct);
        $this->assertSame($premium->offerHash(), $byProduct['plugin:dhalo']['offers'][0]['offer_hash']);

        // Bentuk lama (`product`/`offers` tunggal) tetap menunjuk aktivasi OS supaya
        // layar yang sudah ada tak ikut berubah saat katalog jadi jamak.
        $this->assertSame('dlabsos-core', $res['product']['product_id']);
        $this->assertSame($core->offerHash(), $res['offers'][0]['offer_hash']);
    }

    public function test_catalog_kosong_kalau_belum_ada_produk_terverifikasi(): void
    {
        $res = $this->getJson('/api/plugins/dmarket/catalog')->assertOk()->json();

        $this->assertNull($res['product']);
        $this->assertFalse($res['product_verified']);
        $this->assertSame([], $res['offers']);
    }

    public function test_store_order_resolve_offer_dari_market_store_bukan_input_manual(): void
    {
        $offer = $this->publishOffer();

        $res = $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => $offer->offerId,
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertCreated()->json();

        $this->assertSame('buyer', $res['role']);
        $this->assertSame('submitted', $res['status']);
        $this->assertSame($offer->offerHash(), $res['request_json']['offer_hash']);
        $this->assertSame('dlabsos-core', $res['request_json']['requested_product_id']);
        $this->assertDatabaseHas('dmarket_orders', ['order_id' => $res['order_id'], 'role' => 'buyer']);
    }

    public function test_store_order_passphrase_salah_ditolak_422(): void
    {
        $offer = $this->publishOffer();

        $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => $offer->offerId,
            'passphrase' => 'passphrase-salah-total-2026',
        ])->assertStatus(422);
    }

    /**
     * Dua klik pada tombol yang sama dulu melahirkan DUA order sah, dan penjual
     * menerima dua permintaan yang tak bisa ia bedakan dari dua niat beli
     * sungguhan.
     */
    public function test_submit_dua_kali_beruntun_tak_melahirkan_order_kedua(): void
    {
        $offer = $this->publishOffer();

        $pertama = $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => $offer->offerId,
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertCreated()->json();

        $kedua = $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => $offer->offerId,
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->json();

        $this->assertSame($pertama['order_id'], $kedua['order_id']);
        $this->assertSame(1, OrderRecord::query()->where('role', 'buyer')->count());
    }

    public function test_store_order_offer_id_tak_dikenal_ditolak_422(): void
    {
        $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => 'offer-tak-pernah-dipublish',
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertStatus(422);
    }

    public function test_orders_index_dan_cancel(): void
    {
        $offer = $this->publishOffer();
        $created = $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => $offer->offerId,
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertCreated()->json();

        $this->getJson('/api/plugins/dmarket/orders')->assertOk()
            ->assertJsonFragment(['order_id' => $created['order_id']]);

        $this->postJson("/api/plugins/dmarket/orders/{$created['order_id']}/cancel", [])
            ->assertOk()
            ->assertJsonFragment(['status' => 'cancelled']);
    }

    /**
     * License Center: daftar ini SENGAJA tak lagi menyaring `state = active`.
     * Lisensi yang dicabut/kedaluwarsa dulu lenyap dari layar tanpa jejak —
     * padahal justru itu keadaan yang paling perlu dijelaskan ke pemiliknya,
     * lengkap dengan `reason_code`-nya.
     */
    public function test_licenses_index_menampilkan_semua_termasuk_yang_dicabut(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-1', 'product_id' => 'dlabsos-core', 'node_pubkey' => 'node-x',
            'kind' => 'lifetime', 'state' => 'active', 'effective_expiry' => null, 'reason_code' => null,
        ]);
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-2', 'product_id' => 'dlabsos-core', 'node_pubkey' => 'node-y',
            'kind' => 'lifetime', 'state' => 'revoked', 'effective_expiry' => null, 'reason_code' => 'x',
        ]);
        // Lisensi plugin premium — sebelumnya tak pernah tampil karena difilter ke `dlabsos-core`.
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-3', 'product_id' => 'plugin:dhalo', 'node_pubkey' => 'node-x',
            'kind' => 'lifetime', 'state' => 'active', 'effective_expiry' => null, 'reason_code' => null,
        ]);

        $body = $this->getJson('/api/plugins/dmarket/licenses')->assertOk()->json();

        $this->assertSame(
            ['lic-1', 'lic-2', 'lic-3'],
            collect($body['licenses'])->pluck('license_id')->sort()->values()->all()
        );
        $this->assertSame('x', collect($body['licenses'])->firstWhere('license_id', 'lic-2')['reason_code']);
        // Node yang belum pernah menerima apa pun harus dilaporkan basi, bukan segar.
        $this->assertTrue($body['freshness']['stale']);
        $this->assertSame([], $body['trials']);
    }

    /**
     * License Center ikut memuat kesiapan gerbang core (mode observasi).
     * Yang paling penting di sini: `armed` harus FALSE — kalau layar ini
     * pernah melaporkan gerbang menyala padahal config-nya mati, keputusan
     * mengarmir nanti diambil di atas angka yang salah.
     */
    public function test_licenses_index_memuat_kesiapan_gerbang_core(): void
    {
        $body = $this->getJson('/api/plugins/dmarket/licenses')->assertOk()->json();

        $this->assertFalse($body['gate_readiness']['armed']);
        $this->assertSame(1, $body['gate_readiness']['observed_days']);
        $this->assertArrayHasKey('plugins', $body['gate_readiness']['would_block']);
        $this->assertArrayHasKey('widgets', $body['gate_readiness']['would_block']);
        // Permukaan pemulihan tak boleh ikut terhitung tertutup — itu jalan keluarnya.
        $this->assertNotContains('dmarket', $body['gate_readiness']['would_block']['slugs']);
    }
}
