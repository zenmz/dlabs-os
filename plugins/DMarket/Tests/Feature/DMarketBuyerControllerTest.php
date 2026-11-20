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

/** DMarketBuyerController HTTP glue; the catalog lists every verified product, including premium `plugin:{slug}`. */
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

        // Duplicate accepted: this helper may run several times per test and the same cert only enters once.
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
        // validUntil must be far past the REAL time (the controller uses time()); offersForProduct() rechecks the valid window.
        $offer = $this->vendorOffer($offerId, self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, $binding, $productId, validUntil: 9999999999);
        $offerResult = $pipeline->ingestOffer($offer, $binding, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $offerResult->outcome, $offerResult->reason ?? '');

        return $offer;
    }

    public function test_catalog_shows_verified_products_and_offers(): void
    {
        $offer = $this->publishOffer();

        $res = $this->getJson('/api/plugins/dmarket/catalog')->assertOk()->json();

        $this->assertSame('dlabsos-core', $res['product']['product_id']);
        $this->assertTrue($res['product_verified']);
        $this->assertCount(1, $res['offers']);
        $this->assertSame($offer->offerHash(), $res['offers'][0]['offer_hash']);
    }

    public function test_catalog_shows_premium_products_besides_os_activation(): void
    {
        $core = $this->publishOffer('offer-core-http');
        $premium = $this->publishOffer('offer-premium-http', 'plugin:dhalo');

        $res = $this->getJson('/api/plugins/dmarket/catalog')->assertOk()->json();

        $byProduct = collect($res['products'])->keyBy(fn (array $e) => $e['product']['product_id']);
        $this->assertCount(2, $byProduct);
        $this->assertSame($premium->offerHash(), $byProduct['plugin:dhalo']['offers'][0]['offer_hash']);

        // The singular `product`/`offers` shape keeps pointing at OS activation so existing screens do not change.
        $this->assertSame('dlabsos-core', $res['product']['product_id']);
        $this->assertSame($core->offerHash(), $res['offers'][0]['offer_hash']);
    }

    public function test_catalog_is_empty_when_no_verified_product_exists(): void
    {
        $res = $this->getJson('/api/plugins/dmarket/catalog')->assertOk()->json();

        $this->assertNull($res['product']);
        $this->assertFalse($res['product_verified']);
        $this->assertSame([], $res['offers']);
    }

    public function test_store_order_resolves_offer_from_market_store_not_manual_input(): void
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

    public function test_store_order_wrong_passphrase_is_rejected_422(): void
    {
        $offer = $this->publishOffer();

        $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => $offer->offerId,
            'passphrase' => 'passphrase-salah-total-2026',
        ])->assertStatus(422);
    }

    // Two clicks on the same button must not produce two valid orders.
    public function test_submitting_twice_in_a_row_does_not_create_a_second_order(): void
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

    public function test_store_order_unknown_offer_id_is_rejected_422(): void
    {
        $this->postJson('/api/plugins/dmarket/orders', [
            'offer_id' => 'offer-tak-pernah-dipublish',
            'passphrase' => self::BUYER_PASSPHRASE,
        ])->assertStatus(422);
    }

    public function test_orders_index_and_cancel(): void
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

    // The list deliberately does not filter `state = active`: revoked/expired licenses must stay visible with their reason_code.
    public function test_licenses_index_shows_all_including_revoked(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-1', 'product_id' => 'dlabsos-core', 'node_pubkey' => 'node-x',
            'kind' => 'lifetime', 'state' => 'active', 'effective_expiry' => null, 'reason_code' => null,
        ]);
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-2', 'product_id' => 'dlabsos-core', 'node_pubkey' => 'node-y',
            'kind' => 'lifetime', 'state' => 'revoked', 'effective_expiry' => null, 'reason_code' => 'x',
        ]);
        // Premium plugin license.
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
        // A node that never received anything must be reported stale, not fresh.
        $this->assertTrue($body['freshness']['stale']);
        $this->assertSame([], $body['trials']);
    }

    // `armed` must be FALSE: reporting the gate on while the config is off would corrupt the arming decision.
    public function test_licenses_index_includes_core_gate_readiness(): void
    {
        $body = $this->getJson('/api/plugins/dmarket/licenses')->assertOk()->json();

        $this->assertFalse($body['gate_readiness']['armed']);
        $this->assertSame(1, $body['gate_readiness']['observed_days']);
        $this->assertArrayHasKey('plugins', $body['gate_readiness']['would_block']);
        $this->assertArrayHasKey('widgets', $body['gate_readiness']['would_block']);
        // The recovery surface must not count as closed; it is the way out.
        $this->assertNotContains('dmarket', $body['gate_readiness']['would_block']['slugs']);
    }
}
