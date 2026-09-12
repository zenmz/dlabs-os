<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ReleaseSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogTopic;
use App\Plugins\DMarket\Catalog\CatalogWireCodec;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use App\Plugins\DMarket\Console\Commands\CatalogCatchUpCommand;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\PackageStore;
use App\Plugins\DMarket\Package\PackageWireCodec;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * `catalog:catch-up` (bug WS4 #2 — mirror `LicenseCatchUpCommand`, sebelumnya
 * tak ada sama sekali) — subscribe topic gossip lalu tarik inventory feed
 * kernel, ingest lewat pipeline yang sama dgn `CatalogFeedIngestListener`.
 */
class CatalogCatchUpCommandTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));
    }

    /** notAfter jauh di depan -- CatalogVerifier cek cert->isValidAt(time() nyata), pola sama CatalogFeedIngestListenerTest. */
    private function ingestSellerCert(string $certId, int $holderSeed): void
    {
        $capabilities = [Capability::CatalogPublish->value];
        $holderPubkey = $this->keypair($holderSeed)['public_hex'];
        $template = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    /**
     * notAfter jauh di depan — command memakai `time()` NYATA, sementara fixture
     * bersama `releaseSignerCert()` berhenti berlaku 2001 (dipakai test yang
     * menyuntik `$now` sendiri). Pola sama `ingestSellerCert()` di atas.
     */
    private function ingestReleaseSignerCert(string $certId, int $holderSeed): void
    {
        $holderPubkey = $this->keypair($holderSeed)['public_hex'];
        $template = new ReleaseSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, ['*'], 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new ReleaseSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, ['*'], 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, CertResolver::TYPE_RELEASE_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    public function test_catch_up_subscribe_dgn_members_dari_kontak_dikenal_lalu_ingest_product_dan_offer(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 'endpoint-opaque', str_repeat('ee', 32), notAfter: 99999999999);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core', validUntil: 99999999999);

        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->once()->andReturn([
            ['endpoint_id' => 'kontak-a', 'nickname' => 'A'],
            ['endpoint_id' => 'kontak-b', 'nickname' => 'B'],
        ]);
        // Bug WS4: subscribe TANPA members bikin node jadi "pulau" permanen (topic
        // sudah di-subscribe = bootstrap panggilan berikutnya diabaikan daemon) —
        // members WAJIB diisi dari kontak dikenal kalau --peer tak diisi.
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['kontak-a', 'kontak-b'])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([
            ['event_id' => 'evt-product'],
            ['event_id' => 'evt-offer'],
        ]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-product')->andReturn(['payload' => CatalogWireCodec::encodeProduct($product)]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-offer')->andReturn(['payload' => CatalogWireCodec::encodeOffer($offer, $binding)]);
        $this->app->instance(P2pService::class, $p2p);

        $this->artisan(CatalogCatchUpCommand::class)->assertSuccessful();

        $this->assertSame(StoredProductDefinition::VERIFY_VALID, StoredProductDefinition::find($product->contentHash())->verify_status);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }

    public function test_catch_up_peer_eksplisit_menang_atas_kontak_dikenal(): void
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->never(); // --peer diisi -> tak perlu resolve kontak sama sekali.
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['endpoint-eksplisit-1', 'endpoint-eksplisit-2'])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([]);
        $this->app->instance(P2pService::class, $p2p);

        $this->artisan(CatalogCatchUpCommand::class, ['--peer' => ['endpoint-eksplisit-1', 'endpoint-eksplisit-2']])
            ->assertSuccessful();
    }

    public function test_catch_up_tanpa_kontak_dan_tanpa_peer_tetap_subscribe_dgn_members_kosong(): void
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->once()->andReturn([]);
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, [])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([]);
        $this->app->instance(P2pService::class, $p2p);

        // Tetap sukses (fallback, bukan gagal keras) -- operator diberi tahu via warning di output.
        $this->artisan(CatalogCatchUpCommand::class)
            ->expectsOutputToContain('Tak ada kontak dikenal')
            ->assertSuccessful();
    }

    /**
     * Amplop PackageRelease/PackageWithdrawal lewat di feed KATALOG yang sama.
     * Kalau command ini membuangnya diam-diam, node yang mati saat
     * sebuah release/withdrawal diterbitkan tak punya cara menyusulnya — dan release
     * yang sudah ditarik penerbit tetap terlihat installable di situ.
     */
    public function test_catch_up_ikut_ingest_release_dan_penarikan_paket(): void
    {
        // Produk harus sudah dikenal: release yang produknya belum ada di-quarantine
        // (aturan PackageIngestPipeline), dan itu bukan yang sedang diuji di sini.
        $this->ingestSellerCert('seller-1', 20);
        $this->app->make(CatalogIngestPipeline::class)
            ->ingestProduct($this->productDefinition('plugin:dhalo', 'seller-1', 20), now: 1500);

        $this->ingestReleaseSignerCert('rsc-1', 30);
        $release = $this->packageRelease('rel-1', 'plugin:dhalo', 'rsc-1', 30);
        $withdrawal = $this->packageWithdrawal('wd-1', 'rel-1', 'rsc-1', 30);

        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->once()->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->andReturn([
            ['event_id' => 'evt-release'],
            ['event_id' => 'evt-withdrawal'],
        ]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-release')->andReturn(['payload' => PackageWireCodec::encodeRelease($release)]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-withdrawal')->andReturn(['payload' => PackageWireCodec::encodeWithdrawal($withdrawal)]);
        $this->app->instance(P2pService::class, $p2p);

        $this->artisan(CatalogCatchUpCommand::class, ['--peer' => ['bootstrap-seller']])->assertSuccessful();
        $this->assertSame(StoredPackageRelease::VERIFY_VALID, StoredPackageRelease::find($release->contentHash())->verify_status);

        // Yang paling penting: penarikan ikut tiba, jadi release itu berhenti installable.
        $this->assertTrue($this->app->make(PackageStore::class)->isWithdrawn('rel-1'));
    }

    public function test_catch_up_offer_sebelum_product_di_inventory_jadi_quarantine_lalu_valid_sesudah_reprocess(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 'endpoint-opaque', str_repeat('ee', 32), notAfter: 99999999999);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core', validUntil: 99999999999);

        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['bootstrap-seller'])->andReturn(['ok' => true]);
        // Urutan inventory TERBALIK -- offer duluan, product belakangan.
        $p2p->shouldReceive('feedInventory')->once()->andReturn([
            ['event_id' => 'evt-offer'],
            ['event_id' => 'evt-product'],
        ]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-offer')->andReturn(['payload' => CatalogWireCodec::encodeOffer($offer, $binding)]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-product')->andReturn(['payload' => CatalogWireCodec::encodeProduct($product)]);
        $this->app->instance(P2pService::class, $p2p);

        // Command sendiri yang memanggil reprocessQuarantine() di akhir -> harus tetap VALID walau
        // offer diproses SEBELUM product dalam satu batch inventory yang sama.
        $this->artisan(CatalogCatchUpCommand::class, ['--peer' => ['bootstrap-seller']])->assertSuccessful();

        $this->assertSame(StoredProductDefinition::VERIFY_VALID, StoredProductDefinition::find($product->contentHash())->verify_status);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }
}
