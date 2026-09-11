<?php

namespace Tests\Feature\Http;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderService;
use App\Licensing\Capability;
use App\Licensing\Catalog\CatalogIngestPipeline;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\Models\StoredVendorOffer;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * DMarketResellerController — portal reseller: publish offer dgn ResellerCert,
 * terima & setujui order (menerbitkan lisensi atas kuota reseller), lalu
 * kelola lisensi terbitannya. Menguji bahwa jalur reseller SETARA jalur admin
 * tanpa aturan bisnis kedua (25-reseller-delegation.md).
 */
class DMarketResellerControllerTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string RESELLER_CERT_ID = 'reseller-portal-http';

    private const int RESELLER_HOLDER_SEED = 70;

    private const string ADMIN_CERT_ID = 'admin-portal-http';

    private const int ADMIN_HOLDER_SEED = 71;

    private const int BUYER_SEED = 72;

    private const string BUYER_ENDPOINT = 'buyer-endpoint-reseller-http';

    private const string PASSPHRASE = 'reseller-portal-http-passphrase-2026';

    private const string BASE = '/api/plugins/dmarket-reseller';

    private string $localEndpointId = 'reseller-endpoint-local-http';

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        config(['licensing.root_policy' => [
            'epoch' => self::ROOT_EPOCH,
            'root_keys' => $policy->rootKeys,
            'threshold' => $policy->threshold,
            'valid_from' => $policy->validFrom,
            'valid_until' => $policy->validUntil,
        ]]);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('daemonBase')->andReturn('http://daemon.test');
        $p2p->shouldReceive('listContacts')->andReturn([
            ['endpoint_id' => $this->localEndpointId, 'enc_pubkey' => str_repeat('ab', 32)],
            ['endpoint_id' => self::BUYER_ENDPOINT, 'enc_pubkey' => str_repeat('cd', 32)],
        ]);
        $p2p->shouldReceive('mailboxSend')->andReturnNull();
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);

        Http::fake(['daemon.test/identity' => Http::response(['endpoint_id' => $this->localEndpointId])]);
    }

    protected function tearDown(): void
    {
        @unlink(KeyVaultPaths::envelope($this->vaultRole()));
        @unlink(KeyVaultPaths::attempts($this->vaultRole()));

        parent::tearDown();
    }

    private function vaultRole(string $certId = self::RESELLER_CERT_ID): string
    {
        return "reseller/{$certId}";
    }

    /** not_after jauh di depan: controller memakai `time()` NYATA, bukan waktu fixture. */
    private function ingestResellerCert(int $baseQuota = 5): ResellerCert
    {
        $pubkey = $this->keypair(self::RESELLER_HOLDER_SEED)['public_hex'];
        $args = [DomainSeparation::NETWORK_ID, self::RESELLER_CERT_ID, $pubkey, null, ['*'],
            ['lifetime', 'subscription'], 365, $baseQuota, str_repeat('ab', 32), 1000, 99999999999, self::ROOT_EPOCH];

        $template = new ResellerCert(...[...$args, []]);
        $cert = new ResellerCert(...[...$args, $this->rootSign(self::ROOT_SEEDS, $template->signingBytes())]);

        $event = $this->certIssueEvent('ae-'.self::RESELLER_CERT_ID, 1, null, $cert, CertResolver::TYPE_RESELLER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->app->make(AuthorityIngestPipeline::class)->ingest($event)->outcome);

        return $cert;
    }

    /** Produk authoritative hanya sah dari operational admin — reseller cuma jual di atasnya. */
    private function ingestProduct(string $productId = 'plugin:foo'): void
    {
        $capabilities = [Capability::CatalogPublish->value, Capability::LicenseIssue->value];
        $pubkey = $this->keypair(self::ADMIN_HOLDER_SEED)['public_hex'];
        $args = [DomainSeparation::NETWORK_ID, self::ADMIN_CERT_ID, $pubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH];

        $template = new OperationalSignerCert(...[...$args, []]);
        $cert = new OperationalSignerCert(...[...$args, $this->rootSign(self::ROOT_SEEDS, $template->signingBytes())]);
        $event = $this->certIssueEvent('ae-'.self::ADMIN_CERT_ID, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->app->make(AuthorityIngestPipeline::class)->ingest($event)->outcome);

        $product = $this->productDefinition($productId, self::ADMIN_CERT_ID, self::ADMIN_HOLDER_SEED, availableKinds: ['lifetime', 'subscription'], allowedTermsDays: [365]);
        $result = $this->app->make(CatalogIngestPipeline::class)->ingestProduct($product, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    private function sealResellerEnvelope(): void
    {
        $path = KeyVaultPaths::envelope($this->vaultRole());
        if (is_file($path)) {
            return;
        }

        $adapter = MachineIdResolver::detect();
        $envelope = EnvelopeCodec::seal(
            KeyEnvelope::ROLE_RESELLER, DomainSeparation::NETWORK_ID,
            $this->seedHex(self::RESELLER_HOLDER_SEED), self::PASSPHRASE,
            $adapter->platformNamespace(), $adapter->current(),
        );
        AtomicFile::write($path, $envelope->toJson());
    }

    private function credentials(): array
    {
        return ['cert_id' => self::RESELLER_CERT_ID, 'passphrase' => self::PASSPHRASE];
    }

    private function publishOffer(string $offerId, string $productId = 'plugin:foo'): array
    {
        return $this->postJson(self::BASE.'/offers', [
            'offer_id' => $offerId,
            'product_id' => $productId,
            'kind' => 'lifetime',
            'currency' => 'idr',
            'amount_minor' => 25000,
            ...$this->credentials(),
        ])->assertCreated()->json();
    }

    private function buyerKey(): UnlockedKey
    {
        return new UnlockedKey('buyer', $this->keypair(self::BUYER_SEED)['public_hex'], $this->seedHex(self::BUYER_SEED), 1000);
    }

    /** Buyer memesan offer reseller lalu sisi seller meng-ingest-nya (peran listener mailbox di produksi). */
    private function submittedOrder(string $offerId): string
    {
        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $orders->submit(
            offerId: $offerId,
            requestedTermDays: null,
            buyerReplyAddress: new BuyerReplyAddress(self::BUYER_ENDPOINT, str_repeat('cc', 32), 5000000000),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: time(),
        );
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        return $buyerRecord->order_id;
    }

    private function approveOrder(string $orderId): array
    {
        $orders = $this->app->make(OrderService::class);

        $accepted = $this->postJson(self::BASE."/orders/{$orderId}/accept", [
            'amount_minor' => 25000,
            'currency' => 'idr',
            'payment_instructions' => 'transfer ke rekening reseller',
            ...$this->credentials(),
        ])->assertOk()->json();

        $orders->ingestAccepted($accepted['accepted_json']);
        $buyerRecord = $orders->reportPayment($orderId, 'trx-1', time(), 25000, null, $this->buyerKey(), time());
        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);

        return $this->postJson(self::BASE."/orders/{$orderId}/approve", $this->credentials())->json();
    }

    // ---------------------------------------------------------------

    public function test_generate_key_mengembalikan_pubkey_untuk_didaftarkan(): void
    {
        $response = $this->postJson(self::BASE.'/keys', [
            'cert_id' => self::RESELLER_CERT_ID,
            'passphrase' => self::PASSPHRASE,
        ])->assertCreated();

        $this->assertSame(64, strlen($response->json('holder_pubkey')));
        $this->assertTrue(is_file(KeyVaultPaths::envelope($this->vaultRole())));
    }

    public function test_status_hanya_menawarkan_cert_yang_key_nya_ada_di_mesin_ini(): void
    {
        $this->ingestResellerCert();

        $this->getJson(self::BASE.'/status')->assertOk()->assertJsonPath('available_certs', []);

        $this->sealResellerEnvelope();

        $this->getJson(self::BASE.'/status')->assertOk()
            ->assertJsonPath('available_certs.0.cert_id', self::RESELLER_CERT_ID)
            ->assertJsonPath('cert.effective_quota', 5);
    }

    public function test_reseller_bisa_publish_offer_dgn_cert_nya_sendiri(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();

        $this->publishOffer('offer-reseller-1');

        $row = StoredVendorOffer::query()->where('offer_id', 'offer-reseller-1')->first();
        $this->assertNotNull($row);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, $row->verify_status);
        $this->assertSame(self::RESELLER_CERT_ID, $row->seller_cert_id);
    }

    public function test_offer_di_luar_kinds_cert_reseller_ditolak(): void
    {
        // Cert hanya mengizinkan subscription ≤ 365 hari; produk mengizinkan
        // 365 saja. Offer subscription 400 hari melanggar max_subscription_days.
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();

        $this->postJson(self::BASE.'/offers', [
            'offer_id' => 'offer-terlalu-panjang',
            'product_id' => 'plugin:foo',
            'kind' => 'subscription',
            'term_days' => 400,
            'currency' => 'idr',
            'amount_minor' => 25000,
            ...$this->credentials(),
        ])->assertStatus(422);
    }

    public function test_alur_penuh_order_sampai_lisensi_terbit_atas_kuota_reseller(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishOffer('offer-reseller-2');

        $orderId = $this->submittedOrder('offer-reseller-2');

        $this->getJson(self::BASE.'/orders')->assertOk()->assertJsonFragment(['order_id' => $orderId, 'role' => 'seller']);

        $approved = $this->approveOrder($orderId);
        $this->assertSame('approved', $approved['status']);

        // Kuota terpakai naik 1 — angka yang sama yang ditegakkan QuotaVerifier.
        $this->getJson(self::BASE.'/status')->assertJsonPath('cert.used', 1);

        // Lisensi terbitan muncul di portal (payload dari vault penerbit).
        $this->getJson(self::BASE.'/licenses?cert_id='.self::RESELLER_CERT_ID)->assertOk()
            ->assertJsonPath('licenses.0.license_id', $approved['license_id'])
            ->assertJsonPath('licenses.0.product_id', 'plugin:foo');
    }

    public function test_approve_ditolak_saat_kuota_habis(): void
    {
        $this->ingestResellerCert(baseQuota: 1);
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishOffer('offer-kuota-1');

        $this->approveOrder($this->submittedOrder('offer-kuota-1'));

        // Order kedua atas offer yang sama — kuota sudah habis di order pertama.
        $secondOrder = $this->submittedOrder('offer-kuota-1');
        $orders = $this->app->make(OrderService::class);
        $accepted = $this->postJson(self::BASE."/orders/{$secondOrder}/accept", [
            'amount_minor' => 25000,
            'currency' => 'idr',
            'payment_instructions' => 'transfer',
            ...$this->credentials(),
        ])->assertOk()->json();
        $orders->ingestAccepted($accepted['accepted_json']);
        $buyerRecord = $orders->reportPayment($secondOrder, 'trx-2', time(), 25000, null, $this->buyerKey(), time());
        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);

        $this->postJson(self::BASE."/orders/{$secondOrder}/approve", $this->credentials())->assertStatus(422);

        $this->getJson(self::BASE.'/status')->assertJsonPath('cert.used', 1);
    }

    public function test_revoke_lisensi_terbitan_sendiri(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishOffer('offer-reseller-3');
        $approved = $this->approveOrder($this->submittedOrder('offer-reseller-3'));

        $this->postJson(self::BASE."/licenses/{$approved['license_id']}/revoke", [
            'reason_code' => 'refund',
            ...$this->credentials(),
        ])->assertCreated()->assertJsonPath('license.revoked', true);

        $this->getJson(self::BASE.'/licenses?cert_id='.self::RESELLER_CERT_ID)
            ->assertJsonPath('licenses.0.revoked', true);
    }

    public function test_migrate_device_lisensi_terbitan_sendiri(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishOffer('offer-reseller-4');
        $approved = $this->approveOrder($this->submittedOrder('offer-reseller-4'));

        $this->postJson(self::BASE."/licenses/{$approved['license_id']}/migrate", [
            'new_node_pubkey' => 'node-baru-buyer',
            'reason_code' => 'device_lost',
            ...$this->credentials(),
        ])->assertCreated()->assertJsonPath('license.node_pubkey', 'node-baru-buyer');
    }

    /** Hangus = jalan keluar reseller dari order `accepted` yang buyer-nya tak pernah membayar. */
    public function test_expire_menutup_order_accepted_yang_tenggatnya_lewat(): void
    {
        $orderId = $this->acceptedOrder('offer-reseller-hangus');
        $record = OrderRecord::query()->where('order_id', $orderId)->where('role', 'seller')->first();
        $accepted = $record->accepted_json;
        $accepted['payment_deadline'] = time() - 60;
        $record->update(['accepted_json' => $accepted]);

        $this->postJson(self::BASE."/orders/{$orderId}/expire", [])
            ->assertOk()
            ->assertJsonFragment(['status' => 'expired', 'reason_code' => 'payment-deadline-passed']);
    }

    public function test_expire_sebelum_tenggat_ditolak_422(): void
    {
        $orderId = $this->acceptedOrder('offer-reseller-belum-tenggat');

        $this->postJson(self::BASE."/orders/{$orderId}/expire", [])->assertStatus(422);
        $this->assertSame('accepted', OrderRecord::query()->where('order_id', $orderId)->where('role', 'seller')->first()->status);
    }

    /** Order sampai `accepted` lewat endpoint accept sungguhan (tenggat default 3 hari). */
    private function acceptedOrder(string $offerId): string
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishOffer($offerId);
        $orderId = $this->submittedOrder($offerId);

        $this->postJson(self::BASE."/orders/{$orderId}/accept", [
            'amount_minor' => 25000,
            'currency' => 'idr',
            'payment_instructions' => 'transfer ke rekening reseller',
            ...$this->credentials(),
        ])->assertOk();

        return $orderId;
    }

    public function test_migrate_kedua_kali_tertahan_cooldown(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishOffer('offer-reseller-5');
        $approved = $this->approveOrder($this->submittedOrder('offer-reseller-5'));

        $this->postJson(self::BASE."/licenses/{$approved['license_id']}/migrate", [
            'new_node_pubkey' => 'node-b', 'reason_code' => 'device_lost', ...$this->credentials(),
        ])->assertCreated();

        // Guard 24 jam nyata (MigrationGuard), bukan field mock.
        $response = $this->postJson(self::BASE."/licenses/{$approved['license_id']}/migrate", [
            'new_node_pubkey' => 'node-c', 'reason_code' => 'device_lost', ...$this->credentials(),
        ])->assertStatus(422);

        $this->assertStringContainsString('Cooldown', $response->json('message'));
    }

    public function test_aksi_lisensi_yang_tak_dipegang_node_ini_404(): void
    {
        $this->ingestResellerCert();
        $this->sealResellerEnvelope();

        $this->postJson(self::BASE.'/licenses/LIC-entah-siapa/revoke', [
            'reason_code' => 'x',
            ...$this->credentials(),
        ])->assertStatus(404);
    }

    public function test_passphrase_salah_ditolak(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();

        $this->postJson(self::BASE.'/offers', [
            'offer_id' => 'offer-gagal',
            'product_id' => 'plugin:foo',
            'kind' => 'lifetime',
            'currency' => 'idr',
            'amount_minor' => 1000,
            'cert_id' => self::RESELLER_CERT_ID,
            'passphrase' => 'passphrase-yang-jelas-salah',
        ])->assertStatus(422);

        $this->assertNull(StoredVendorOffer::query()->where('offer_id', 'offer-gagal')->first());
    }

    /**
     * Inbox dulu `where('role','seller')` polos, sehingga order untuk offer
     * ADMIN ikut nongol di portal reseller — dan sebaliknya. Satu node memang
     * boleh memegang dua peran, tapi panelnya harus tetap terpisah.
     */
    public function test_inbox_hanya_menampilkan_order_untuk_cert_reseller_sendiri(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();

        $this->publishOffer('offer-milik-saya');
        $this->publishAdminOffer('offer-milik-admin');

        $milikSaya = $this->submittedOrder('offer-milik-saya');
        $milikAdmin = $this->submittedOrder('offer-milik-admin');

        $this->getJson(self::BASE.'/orders')->assertOk()
            ->assertJsonCount(1, 'orders')
            ->assertJsonPath('orders.0.order_id', $milikSaya)
            ->assertJsonMissing(['order_id' => $milikAdmin])
            // Offer admin ADA di katalog lokal — ia milik orang lain, bukan
            // "tak dikenal".
            ->assertJsonCount(0, 'unknown_orders');
    }

    /**
     * Filter inbox saja tak cukup: endpoint approve tetap bisa ditembak
     * langsung dengan order id apa pun.
     */
    public function test_approve_order_milik_cert_lain_ditolak_403(): void
    {
        $this->ingestResellerCert();
        $this->ingestProduct();
        $this->sealResellerEnvelope();
        $this->publishAdminOffer('offer-milik-admin');

        $orderId = $this->submittedOrder('offer-milik-admin');

        $this->postJson(self::BASE."/orders/{$orderId}/approve", $this->credentials())
            ->assertStatus(403);

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    /** Offer atas nama cert ADMIN — key operational-nya sengaja tak pernah ada di mesin ini. */
    private function publishAdminOffer(string $offerId, string $productId = 'plugin:foo'): void
    {
        $pipeline = $this->app->make(CatalogIngestPipeline::class);

        $binding = $this->signerEndpointBinding(
            "binding-{$offerId}", self::ADMIN_CERT_ID, self::ADMIN_HOLDER_SEED,
            $this->localEndpointId, str_repeat('ef', 32),
        );
        $offer = $this->vendorOffer($offerId, self::ADMIN_CERT_ID, self::ADMIN_HOLDER_SEED, $binding, $productId, validUntil: 9999999999);

        $result = $pipeline->ingestOffer($offer, $binding, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }
}
