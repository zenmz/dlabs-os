<?php

namespace Tests\Feature\Http;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderService;
use App\Commerce\Order\OrderVertical;
use App\Licensing\Capability;
use App\Licensing\Catalog\CatalogIngestPipeline;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\StoredAuthorityEvent;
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
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/** DMarketOrderApprovalController — HTTP glue sisi seller (approval) → OrderService::accept/reject/approve (WS2). */
class DMarketOrderApprovalControllerTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string SELLER_CERT_ID = 'seller-approval-http';

    private const int SELLER_HOLDER_SEED = 50;

    private const int SELLER_ENDPOINT_HOLDER_SEED = 51;

    private const string BUYER_ENDPOINT = 'buyer-endpoint-approval-http';

    private const string OPERATIONAL_PASSPHRASE = 'operational-http-test-passphrase-2026';

    private string $sellerEndpointId;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $this->sellerEndpointId = $this->keypair(self::SELLER_ENDPOINT_HOLDER_SEED)['public_hex'];

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->andReturn([
            ['endpoint_id' => $this->sellerEndpointId], ['endpoint_id' => self::BUYER_ENDPOINT],
        ]);
        $p2p->shouldReceive('mailboxSend')->andReturnNull();
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);

        // Envelope operational-admin di-seal DETERMINISTIK dari seed SELLER_HOLDER_SEED
        // (bukan HotKeyVault::generate() yang random) -- pubkey-nya WAJIB persis sama
        // dgn holder_pubkey OperationalSignerCert yang dibangun BuildsLicenseFixtures::operationalCert(),
        // supaya IssuerEvent/ProductDefinition yang ditandatangani via unlock passphrase controller
        // lolos verifikasi (issuer_pubkey harus cocok holder_pubkey cert). Path PER cert_id
        // (`operational-signer/{cert_id}`), BUKAN slot tetap ROLE_OPERATIONAL_ADMIN — konsisten
        // `DMarketOrderApprovalController::unlockSignerKey()` (meniru `DMarketOpsController::hotKeyVaultFor()`).
        $envelopePath = KeyVaultPaths::envelope(self::keyVaultRole());
        if (! is_file($envelopePath)) {
            $adapter = MachineIdResolver::detect();
            $envelope = EnvelopeCodec::seal(
                KeyEnvelope::ROLE_OPERATIONAL_ADMIN, DomainSeparation::NETWORK_ID,
                $this->seedHex(self::SELLER_HOLDER_SEED), self::OPERATIONAL_PASSPHRASE,
                $adapter->platformNamespace(), $adapter->current(),
            );
            AtomicFile::write($envelopePath, $envelope->toJson());
        }
    }

    protected function tearDown(): void
    {
        @unlink(KeyVaultPaths::envelope(self::keyVaultRole()));
        @unlink(KeyVaultPaths::attempts(self::keyVaultRole()));

        parent::tearDown();
    }

    private static function keyVaultRole(): string
    {
        return 'operational-signer/'.self::SELLER_CERT_ID;
    }

    /**
     * Beda dari `BuildsLicenseFixtures::operationalCert()` (not_after hardcode
     * 999999999 = tahun 2001, cukup utk test yang selalu pakai `now` fixture) —
     * di sini `approve()`/`accept()` controller pakai `time()` NYATA, jadi cert
     * WAJIB valid jauh melampaui waktu sungguhan saat test jalan.
     */
    private function ensureSellerCertReady(): void
    {
        $capabilities = [Capability::LicenseIssue->value, Capability::LicenseRenew->value, Capability::CatalogPublish->value];
        $holderPubkey = $this->keypair(self::SELLER_HOLDER_SEED)['public_hex'];
        $template = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, self::SELLER_CERT_ID, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, self::SELLER_CERT_ID, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );
        $event = $this->certIssueEvent('ae-cert-'.self::SELLER_CERT_ID, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);

        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    private function buyerKey(): UnlockedKey
    {
        return new UnlockedKey('buyer', $this->keypair(60)['public_hex'], $this->seedHex(60), 1000);
    }

    /** Submit order role=buyer lalu ingest sisi seller (role=seller) — pola sama OrderServiceTest, dua row satu DB. */
    private function submittedSellerOrder(string $offerId = 'offer-approval-http'): string
    {
        $this->ensureSellerCertReady();
        $pipeline = $this->app->make(CatalogIngestPipeline::class);

        $product = $this->productDefinition('dlabsos-core', self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED);
        $pipeline->ingestProduct($product, now: 1000);

        $binding = $this->signerEndpointBinding("binding-{$offerId}", self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, self::SELLER_ENDPOINT_HOLDER_SEED, str_repeat('ee', 32));
        $offer = $this->vendorOffer($offerId, self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, $binding, 'dlabsos-core', validUntil: 9999999999);
        $offerResult = $pipeline->ingestOffer($offer, $binding, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $offerResult->outcome, $offerResult->reason ?? '');

        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $orders->submit(
            offerId: $offer->offerId,
            requestedTermDays: null,
            buyerReplyAddress: new BuyerReplyAddress(self::BUYER_ENDPOINT, str_repeat('cc', 32), 5000000000),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        return $buyerRecord->order_id;
    }

    public function test_orders_index_role_seller(): void
    {
        $orderId = $this->submittedSellerOrder();

        $this->getJson('/api/plugins/dmarket-order-approval/orders')->assertOk()
            ->assertJsonFragment(['order_id' => $orderId, 'role' => 'seller']);
    }

    /**
     * Inbox dulu `where('role','seller')` polos — semua order penjual di node
     * ini muncul di panel admin, termasuk milik reseller. Satu node memang
     * boleh memegang banyak peran, tapi `00-overview.md` menjanjikan UI-nya
     * terpisah per mode supaya aksi privileged tak tercampur.
     */
    public function test_inbox_hanya_menampilkan_order_untuk_cert_yang_key_nya_ada(): void
    {
        $milikSaya = $this->submittedSellerOrder();
        $milikOrangLain = $this->foreignSellerOrder();

        $this->getJson('/api/plugins/dmarket-order-approval/orders')->assertOk()
            ->assertJsonCount(1, 'orders')
            ->assertJsonPath('orders.0.order_id', $milikSaya)
            ->assertJsonMissing(['order_id' => $milikOrangLain]);
    }

    /**
     * Order untuk offer cert LAIN tak boleh bisa di-approve dengan cert ini,
     * walau key cert ini ada di mesin. Filter inbox saja tak menutupnya —
     * endpoint-nya tetap bisa ditembak langsung.
     */
    public function test_approve_order_milik_cert_lain_ditolak_403(): void
    {
        $orderId = $this->foreignSellerOrder();

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/approve", [
            'cert_id' => self::SELLER_CERT_ID,
            'passphrase' => self::OPERATIONAL_PASSPHRASE,
        ])->assertStatus(403);

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    /**
     * Filter `vertical` juga hilang sebelum ini, jadi order barang fisik
     * (yang tak punya jalan menuju `approved` sama sekali) ikut nongol di
     * inbox lisensi.
     */
    public function test_order_vertikal_marketplace_tidak_masuk_inbox_lisensi(): void
    {
        $orderId = $this->submittedSellerOrder();
        OrderRecord::query()->where('order_id', $orderId)->where('role', 'seller')
            ->update(['vertical' => OrderVertical::Marketplace->value]);

        $this->getJson('/api/plugins/dmarket-order-approval/orders')->assertOk()
            ->assertJsonCount(0, 'orders')
            ->assertJsonCount(0, 'unknown_orders');
    }

    /**
     * Order yang offer-nya tak ada di katalog lokal (mesin di-restore tanpa
     * katalog) tak boleh lenyap diam-diam — ia muncul di keranjang terpisah.
     */
    public function test_order_tanpa_offer_lokal_muncul_di_keranjang_tak_dikenal(): void
    {
        $orderId = $this->submittedSellerOrder();
        OrderRecord::query()->where('order_id', $orderId)->where('role', 'seller')
            ->update(['seller_cert_id' => null]);
        StoredVendorOffer::query()->delete();

        $this->getJson('/api/plugins/dmarket-order-approval/orders')->assertOk()
            ->assertJsonCount(0, 'orders')
            ->assertJsonCount(1, 'unknown_orders')
            ->assertJsonPath('unknown_orders.0.order_id', $orderId);
    }

    /**
     * Order untuk cert penjual LAIN — certnya sah & terdaftar di forest, tapi
     * key-nya tak pernah ada di mesin ini (tak ada envelope yang di-seal).
     */
    private function foreignSellerOrder(): string
    {
        $certId = 'seller-lain-approval-http';
        $holderSeed = 52;

        // Cert pertama harus ada dulu: chain authority root berurutan, jadi
        // event kedua wajib menyambung ke hash event pertama.
        if (StoredAuthorityEvent::query()->where('authority_sequence', 1)->doesntExist()) {
            $this->ensureSellerCertReady();
        }
        $prev = StoredAuthorityEvent::query()->where('authority_sequence', 1)->firstOrFail();

        $capabilities = [Capability::LicenseIssue->value, Capability::CatalogPublish->value];
        $holderPubkey = $this->keypair($holderSeed)['public_hex'];
        $template = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );
        $event = $this->certIssueEvent('ae-cert-'.$certId, 2, $prev->event_hash, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $ingest = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $ingest->outcome, $ingest->reason ?? '');

        $pipeline = $this->app->make(CatalogIngestPipeline::class);
        $pipeline->ingestProduct($this->productDefinition('produk-lain', $certId, $holderSeed), now: 1000);

        // Endpoint P2P-nya sengaja sama: yang membedakan order ini bukan lewat
        // mana ia dikirim, tapi cert siapa yang menandatangani offer-nya.
        $binding = $this->signerEndpointBinding('binding-lain', $certId, $holderSeed, self::SELLER_ENDPOINT_HOLDER_SEED, str_repeat('ef', 32));
        $offer = $this->vendorOffer('offer-lain', $certId, $holderSeed, $binding, 'produk-lain', validUntil: 9999999999);
        $offerResult = $pipeline->ingestOffer($offer, $binding, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $offerResult->outcome, $offerResult->reason ?? '');

        $orders = $this->app->make(OrderService::class);
        $buyerRecord = $orders->submit(
            offerId: $offer->offerId,
            requestedTermDays: null,
            buyerReplyAddress: new BuyerReplyAddress(self::BUYER_ENDPOINT, str_repeat('cc', 32), 5000000000),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
        );
        $orders->ingestIncomingRequest($buyerRecord->request_json);

        return $buyerRecord->order_id;
    }

    public function test_accept_lalu_approve_menerbitkan_lisensi(): void
    {
        $orderId = $this->submittedSellerOrder();

        $accepted = $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/accept", [
            'amount_minor' => 10000,
            'currency' => 'idr',
            'payment_instructions' => 'transfer ke bank X',
            'cert_id' => self::SELLER_CERT_ID,
            'passphrase' => self::OPERATIONAL_PASSPHRASE,
        ])->assertOk()->assertJsonFragment(['status' => 'accepted'])->json();

        // Buyer lapor bayar via OrderService langsung (di luar cakupan controller ini) —
        // row lokal buyer WAJIB di-"ingest" dulu (persis peran DMarketOrderMailboxListener produksi).
        $orders = $this->app->make(OrderService::class);
        $orders->ingestAccepted($accepted['accepted_json']);
        $buyerRecord = $orders->reportPayment($orderId, 'trx-1', time(), 10000, null, $this->buyerKey(), time());
        $orders->ingestPaymentReported($buyerRecord->payment_reported_json);

        $res = $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/approve", [
            'cert_id' => self::SELLER_CERT_ID,
            'passphrase' => self::OPERATIONAL_PASSPHRASE,
        ])->assertOk()->json();

        $this->assertSame('approved', $res['status']);
        $this->assertNotNull($res['license_id']);
        $this->assertSame(1, StoredIssuerEvent::query()->count());
    }

    public function test_accept_passphrase_salah_ditolak_422(): void
    {
        $orderId = $this->submittedSellerOrder();

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/accept", [
            'amount_minor' => 10000,
            'currency' => 'idr',
            'payment_instructions' => 'transfer ke bank X',
            'cert_id' => self::SELLER_CERT_ID,
            'passphrase' => 'passphrase-salah-total-2026',
        ])->assertStatus(422);
    }

    public function test_reject_transisi_lokal_tanpa_passphrase(): void
    {
        $orderId = $this->submittedSellerOrder();

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/reject", [
            'reason_code' => 'produk-habis',
        ])->assertOk()->assertJsonFragment(['status' => 'rejected', 'reason_code' => 'produk-habis']);
    }

    /** Hangus = jalan keluar penjual dari order `accepted` yang buyer-nya tak pernah membayar. */
    public function test_expire_menutup_order_accepted_yang_tenggatnya_lewat(): void
    {
        $orderId = $this->acceptedSellerOrder(deadlineDays: 3);
        // Mundurkan tenggat yang tersimpan seolah 3 hari sudah lewat.
        $record = OrderRecord::query()->where('order_id', $orderId)->where('role', 'seller')->first();
        $accepted = $record->accepted_json;
        $accepted['payment_deadline'] = time() - 60;
        $record->update(['accepted_json' => $accepted]);

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/expire", [])
            ->assertOk()
            ->assertJsonFragment(['status' => 'expired', 'reason_code' => 'payment-deadline-passed']);
    }

    public function test_expire_sebelum_tenggat_ditolak_422(): void
    {
        $orderId = $this->acceptedSellerOrder(deadlineDays: 3);

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/expire", [])->assertStatus(422);
        $this->assertSame('accepted', OrderRecord::query()->where('order_id', $orderId)->where('role', 'seller')->first()->status);
    }

    public function test_expire_dari_status_submitted_ditolak_422(): void
    {
        $orderId = $this->submittedSellerOrder();

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/expire", [])->assertStatus(422);
    }

    /** Order yang sudah `accepted` di sisi seller lewat endpoint accept sungguhan. */
    private function acceptedSellerOrder(int $deadlineDays): string
    {
        $orderId = $this->submittedSellerOrder();

        $this->postJson("/api/plugins/dmarket-order-approval/orders/{$orderId}/accept", [
            'amount_minor' => 10000,
            'currency' => 'idr',
            'payment_instructions' => 'transfer ke bank X',
            'deadline_days' => $deadlineDays,
            'cert_id' => self::SELLER_CERT_ID,
            'passphrase' => self::OPERATIONAL_PASSPHRASE,
        ])->assertOk();

        return $orderId;
    }
}
