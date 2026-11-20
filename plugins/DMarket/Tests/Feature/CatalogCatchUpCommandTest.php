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

/** `catalog:catch-up`: subscribe the gossip topic, pull the kernel feed inventory, ingest through the same pipeline as `CatalogFeedIngestListener`. */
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

    // notAfter far ahead: CatalogVerifier checks cert->isValidAt() against the real time().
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

    // notAfter far ahead: the command uses the real time(), unlike the shared releaseSignerCert() (expired 2001).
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

    public function test_catch_up_subscribes_with_members_from_known_contacts_then_ingests_product_and_offer(): void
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
        // Subscribing without members leaves the node an island (daemon ignores later bootstraps), so members come from known contacts.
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

    public function test_catch_up_explicit_peer_wins_over_known_contacts(): void
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->never(); // --peer given -> no need to resolve contacts at all.
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['endpoint-eksplisit-1', 'endpoint-eksplisit-2'])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([]);
        $this->app->instance(P2pService::class, $p2p);

        $this->artisan(CatalogCatchUpCommand::class, ['--peer' => ['endpoint-eksplisit-1', 'endpoint-eksplisit-2']])
            ->assertSuccessful();
    }

    public function test_catch_up_without_contacts_or_peer_still_subscribes_with_empty_members(): void
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->once()->andReturn([]);
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, [])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([]);
        $this->app->instance(P2pService::class, $p2p);

        // Still succeeds (fallback); the operator is warned in the output.
        $this->artisan(CatalogCatchUpCommand::class)
            ->expectsOutputToContain('No known contacts')
            ->assertSuccessful();
    }

    // PackageRelease/PackageWithdrawal envelopes share the catalog feed; dropping them would leave withdrawn releases installable.
    public function test_catch_up_also_ingests_package_release_and_withdrawal(): void
    {
        // Product must be known first: a release whose product is missing is quarantined, which is not under test here.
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

        // The withdrawal arrives too, so the release stops being installable.
        $this->assertTrue($this->app->make(PackageStore::class)->isWithdrawn('rel-1'));
    }

    public function test_catch_up_offer_before_product_in_inventory_is_quarantined_then_valid_after_reprocess(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 'endpoint-opaque', str_repeat('ee', 32), notAfter: 99999999999);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core', validUntil: 99999999999);

        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['bootstrap-seller'])->andReturn(['ok' => true]);
        // Inventory order is REVERSED: offer first, product last.
        $p2p->shouldReceive('feedInventory')->once()->andReturn([
            ['event_id' => 'evt-offer'],
            ['event_id' => 'evt-product'],
        ]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-offer')->andReturn(['payload' => CatalogWireCodec::encodeOffer($offer, $binding)]);
        $p2p->shouldReceive('feedGet')->with($feedId, 'evt-product')->andReturn(['payload' => CatalogWireCodec::encodeProduct($product)]);
        $this->app->instance(P2pService::class, $p2p);

        // The command calls reprocessQuarantine() at the end, so the offer ends VALID though processed before the product.
        $this->artisan(CatalogCatchUpCommand::class, ['--peer' => ['bootstrap-seller']])->assertSuccessful();

        $this->assertSame(StoredProductDefinition::VERIFY_VALID, StoredProductDefinition::find($product->contentHash())->verify_status);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }
}
