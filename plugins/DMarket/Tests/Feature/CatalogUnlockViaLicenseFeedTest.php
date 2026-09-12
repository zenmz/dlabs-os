<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Licensing\Store\WireCodec;
use App\Listeners\LicenseFeedIngestListener;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * offer/product katalog yang di-QUARANTINE karena
 * cert seller/publisher-nya belum tiba HANYA ter-unlock kalau event KATALOG
 * lain kebetulan tiba (memicu `CatalogFeedIngestListener`) atau operator
 * `catalog:catch-up` manual. Kalau cert governance tiba lewat feed LISENSI
 * live (`LicenseFeedIngestListener`, topic terpisah), quarantine katalog tak
 * pernah di-reprocess → offer nyangkut selamanya.
 *
 * Test ini LEWAT `LicenseFeedIngestListener` (bukan `CatalogIngestPipeline`
 * langsung seperti `CatalogIngestPipelineTest`) — membuktikan lintas-feed
 * unlock yang jadi inti bug.
 */
class CatalogUnlockViaLicenseFeedTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    /** Jauh melampaui `time()` nyata — listener reprocess pakai `time()` (cert/offer wajib masih berlaku). */
    private const int FAR_FUTURE = 99999999999;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));
    }

    /** cert-issue AuthorityEvent utk cert dgn not_after jauh di depan (belum di-ingest — dikirim lewat feed). */
    private function certIssueFeedEvent(string $certId, int $holderSeed): AuthorityEvent
    {
        $capabilities = [Capability::CatalogPublish->value];
        $holderPubkey = $this->keypair($holderSeed)['public_hex'];
        $template = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $capabilities, ['*'], null, 1000, self::FAR_FUTURE, self::ROOT_EPOCH, [],
        );
        $cert = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $capabilities, ['*'], null, 1000, self::FAR_FUTURE, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );

        return $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
    }

    private function licenseFeedFrame(array $wireEnvelope): array
    {
        return [
            'type' => 'feed',
            'app' => LicenseTopic::APP,
            'feed_id' => LicenseTopic::feedId(DomainSeparation::NETWORK_ID),
            'event_id' => 'kernel-event-id-irrelevant',
            'seq' => 1,
            'sender' => 'irrelevant',
            'payload' => base64_encode(json_encode($wireEnvelope)),
        ];
    }

    public function test_cert_via_feed_lisensi_membuka_quarantine_katalog(): void
    {
        $now = time();

        // Product + offer masuk MarketStore saat cert seller BELUM ada -> QUARANTINE.
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 'endpoint-opaque', str_repeat('ee', 32), notAfter: self::FAR_FUTURE);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core', validUntil: self::FAR_FUTURE);

        $pipeline = $this->app->make(CatalogIngestPipeline::class);
        $pipeline->ingestProduct($product, $now);
        $pipeline->ingestOffer($offer, $binding, $now);

        $this->assertSame(StoredProductDefinition::VERIFY_QUARANTINED, StoredProductDefinition::find($product->contentHash())->verify_status);
        $this->assertSame(StoredVendorOffer::VERIFY_QUARANTINED, StoredVendorOffer::find($offer->offerHash())->verify_status);

        // Cert seller tiba lewat feed LISENSI (bukan feed katalog) -> LicenseFeedIngestListener.
        $certEvent = $this->certIssueFeedEvent('seller-1', 20);
        $frame = $this->licenseFeedFrame(WireCodec::encodeAuthorityEvent($certEvent));

        $this->app->make(LicenseFeedIngestListener::class)->handle(new P2pInboundEvent($frame));

        // Quarantine katalog ikut ter-reprocess -> product & offer jadi valid.
        $this->assertSame(StoredProductDefinition::VERIFY_VALID, StoredProductDefinition::find($product->contentHash())->verify_status);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }
}
