<?php

namespace Tests\Feature\Http;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * DMarketCatalogController — HTTP glue admin katalog → CatalogPublishService.
 * `SignerEndpointBinding` cuma butuh signature signer key (opsi (a))
 * — controller yang menghitungnya, test tak perlu kirim signature
 * apa pun lagi.
 */
class DMarketCatalogControllerTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string CERT_ID = 'seller-catalog-http';

    private const int SIGNER_HOLDER_SEED = 70;

    private const int ENDPOINT_HOLDER_SEED = 71;

    private const string PASSPHRASE = 'catalog-http-test-passphrase-2026';

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('daemonBase')->andReturn('http://daemon.test');
        $p2p->shouldReceive('listContacts')->andReturn([]);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);

        Http::fake(['*' => Http::response(['endpoint_id' => 'unused-identity-fallback'])]);

        // Envelope operational-admin di-seal DETERMINISTIK dari SIGNER_HOLDER_SEED
        // (bukan HotKeyVault::generate() random) supaya pubkey-nya cocok holder_pubkey
        // cert yang di-ensure di bawah — sama pola DMarketOrderApprovalControllerTest.
        // Path PER cert_id (`operational-signer/{cert_id}`), BUKAN slot tetap
        // ROLE_OPERATIONAL_ADMIN — konsisten `DMarketCatalogController::unlockSignerKey()`
        // (yang meniru `DMarketOpsController::hotKeyVaultFor()`).
        $envelopePath = KeyVaultPaths::envelope(self::keyVaultRole());
        if (! is_file($envelopePath)) {
            $adapter = MachineIdResolver::detect();
            $envelope = EnvelopeCodec::seal(
                KeyEnvelope::ROLE_OPERATIONAL_ADMIN, DomainSeparation::NETWORK_ID,
                $this->seedHex(self::SIGNER_HOLDER_SEED), self::PASSPHRASE,
                $adapter->platformNamespace(), $adapter->current(),
            );
            AtomicFile::write($envelopePath, $envelope->toJson());
        }

        $this->ensureSellerCertReady();
    }

    protected function tearDown(): void
    {
        @unlink(KeyVaultPaths::envelope(self::keyVaultRole()));
        @unlink(KeyVaultPaths::attempts(self::keyVaultRole()));

        parent::tearDown();
    }

    private static function keyVaultRole(): string
    {
        return 'operational-signer/'.self::CERT_ID;
    }

    /** not_after jauh di depan (bukan hardcode BuildsLicenseFixtures) -- controller pakai time() nyata. */
    private function ensureSellerCertReady(): void
    {
        $capabilities = [Capability::LicenseIssue->value, Capability::CatalogPublish->value];
        $holderPubkey = $this->keypair(self::SIGNER_HOLDER_SEED)['public_hex'];
        $template = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, self::CERT_ID, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, self::CERT_ID, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );
        $event = $this->certIssueEvent('ae-cert-'.self::CERT_ID, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);

        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    private function productPayload(): array
    {
        return [
            'product_id' => 'dlabsos-core',
            'display_name' => 'DLabsOS Core',
            'description' => 'Aktivasi OS inti.',
            'available_kinds' => ['lifetime'],
            'terms_version' => 'v1',
            'terms_hash' => str_repeat('te', 32),
            'status' => 'active',
            'cert_id' => self::CERT_ID,
            'passphrase' => self::PASSPHRASE,
        ];
    }

    public function test_store_product_menerbitkan_product_definition(): void
    {
        $res = $this->postJson('/api/plugins/dmarket-catalog/products', $this->productPayload())
            ->assertCreated()->json();

        $this->assertSame('dlabsos-core', $res['product_id']);
        $this->assertDatabaseHas('dmarket_catalog_products', ['product_id' => 'dlabsos-core', 'verify_status' => 'valid']);
    }

    public function test_store_product_passphrase_salah_ditolak_422(): void
    {
        $payload = $this->productPayload();
        $payload['passphrase'] = 'passphrase-salah-total-2026';

        $this->postJson('/api/plugins/dmarket-catalog/products', $payload)->assertStatus(422);
    }

    public function test_store_offer_menerbitkan_vendor_offer(): void
    {
        $this->postJson('/api/plugins/dmarket-catalog/products', $this->productPayload())->assertCreated();

        $endpointId = $this->keypair(self::ENDPOINT_HOLDER_SEED)['public_hex'];

        $res = $this->postJson('/api/plugins/dmarket-catalog/offers', [
            'offer_id' => 'offer-catalog-http-1',
            'product_id' => 'dlabsos-core',
            'kind' => 'lifetime',
            'currency' => 'idr',
            'amount_minor' => 750000,
            'cert_id' => self::CERT_ID,
            'passphrase' => self::PASSPHRASE,
            'binding' => [
                'binding_id' => 'binding-catalog-http-1',
                'endpoint_id' => $endpointId,
                'encryption_pubkey' => str_repeat('ee', 32),
                'not_before' => 1000,
                'not_after' => 99999999999,
            ],
        ])->assertCreated()->json();

        $this->assertSame('offer-catalog-http-1', $res['offer_id']);
        $this->assertDatabaseHas('dmarket_catalog_offers', ['offer_id' => 'offer-catalog-http-1', 'verify_status' => 'valid']);
    }

    public function test_store_offer_passphrase_salah_ditolak_422(): void
    {
        $this->postJson('/api/plugins/dmarket-catalog/products', $this->productPayload())->assertCreated();

        $this->postJson('/api/plugins/dmarket-catalog/offers', [
            'offer_id' => 'offer-catalog-http-2',
            'product_id' => 'dlabsos-core',
            'kind' => 'lifetime',
            'currency' => 'idr',
            'amount_minor' => 750000,
            'cert_id' => self::CERT_ID,
            'passphrase' => 'passphrase-salah-total-2026',
            'binding' => [
                'binding_id' => 'binding-catalog-http-2',
                'endpoint_id' => $this->keypair(self::ENDPOINT_HOLDER_SEED)['public_hex'],
                'encryption_pubkey' => str_repeat('ee', 32),
            ],
        ])->assertStatus(422);
    }

    public function test_status_dan_index(): void
    {
        $this->postJson('/api/plugins/dmarket-catalog/products', $this->productPayload())->assertCreated();

        $this->getJson('/api/plugins/dmarket-catalog/status')->assertOk()
            ->assertJsonFragment(['products_valid' => 1]);

        $this->getJson('/api/plugins/dmarket-catalog/products')->assertOk()
            ->assertJsonFragment(['product_id' => 'dlabsos-core']);
    }
}
