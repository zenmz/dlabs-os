<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogTopic;
use App\Plugins\DMarket\Catalog\CatalogWireCodec;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use App\Plugins\DMarket\Listeners\CatalogFeedIngestListener;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/** SSE ingest side of the MarketStore forest; mirrors `LicenseFeedIngestListenerTest` with another topic and wire codec. */
class CatalogFeedIngestListenerTest extends TestCase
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

    // Unlike BuildsLicenseFixtures::operationalCert() (expired 2001), the listener uses the real time(), so the cert must stay valid far ahead.
    private function ingestSellerCert(string $certId = 'seller-1', int $holderSeed = 20): void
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

    private function feedFrame(array $wireEnvelope): array
    {
        return [
            'type' => 'feed',
            'app' => CatalogTopic::APP,
            'feed_id' => CatalogTopic::feedId(DomainSeparation::NETWORK_ID),
            'event_id' => 'kernel-event-id-irrelevant',
            'seq' => 1,
            'sender' => 'irrelevant',
            'payload' => base64_encode(json_encode($wireEnvelope)),
        ];
    }

    public function test_listener_ignores_event_types_other_than_feed(): void
    {
        $listener = app(CatalogFeedIngestListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'message', 'app' => CatalogTopic::APP]));

        $this->assertSame(0, StoredProductDefinition::query()->count());
    }

    public function test_listener_ignores_mismatched_app_or_feed_id(): void
    {
        $listener = app(CatalogFeedIngestListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'feed', 'app' => 'bukan-dmarket-catalog', 'feed_id' => 'x', 'payload' => '']));

        $this->assertSame(0, StoredProductDefinition::query()->count());
    }

    public function test_listener_ingests_valid_product_from_feed_frame(): void
    {
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);

        $frame = $this->feedFrame(CatalogWireCodec::encodeProduct($product));
        app(CatalogFeedIngestListener::class)->handle(new P2pInboundEvent($frame));

        $this->assertSame(StoredProductDefinition::VERIFY_VALID, StoredProductDefinition::find($product->contentHash())->verify_status);
    }

    public function test_listener_reprocesses_quarantine_after_product_arrives_late(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        // notAfter/validUntil far ahead: the listener uses the real time().
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 'endpoint-opaque', str_repeat('ee', 32), notAfter: 99999999999);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core', validUntil: 99999999999);

        $listener = app(CatalogFeedIngestListener::class);

        // Offer arrives first via the feed; no product yet -> quarantine.
        $listener->handle(new P2pInboundEvent($this->feedFrame(CatalogWireCodec::encodeOffer($offer, $binding))));
        $this->assertSame(StoredVendorOffer::VERIFY_QUARANTINED, StoredVendorOffer::find($offer->offerHash())->verify_status);

        // Product follows via the feed -> the listener reprocesses quarantine at the end of handle().
        $listener->handle(new P2pInboundEvent($this->feedFrame(CatalogWireCodec::encodeProduct($product))));

        $this->assertSame(StoredProductDefinition::VERIFY_VALID, StoredProductDefinition::find($product->contentHash())->verify_status);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }
}
