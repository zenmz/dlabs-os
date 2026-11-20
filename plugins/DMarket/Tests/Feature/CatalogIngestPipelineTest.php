<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Events\AuthorityEventStored;
use App\Licensing\Canonical;
use App\Licensing\Capability;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Event;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/** `CatalogIngestPipeline`: offers/products with missing references are QUARANTINED (not rejected), then healed by `reprocessQuarantine()`. */
class CatalogIngestPipelineTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private CatalogIngestPipeline $pipeline;

    private AuthorityIngestPipeline $authorityPipeline;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $certResolver = $this->certResolver();

        $this->authorityPipeline = new AuthorityIngestPipeline($resolver, $certResolver);
        $this->pipeline = new CatalogIngestPipeline(new CatalogVerifier($certResolver, $resolver));
    }

    private function ingestSellerCert(string $certId = 'seller-1', int $holderSeed = 20): void
    {
        $cert = $this->operationalCert($certId, $holderSeed, [Capability::CatalogPublish->value], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->authorityPipeline->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    public function test_ingest_valid_product_is_stored_directly(): void
    {
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);

        $result = $this->pipeline->ingestProduct($product, now: 1500);

        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
        $row = StoredProductDefinition::find($product->contentHash());
        $this->assertNotNull($row);
        $this->assertSame(StoredProductDefinition::VERIFY_VALID, $row->verify_status);
    }

    /** A binding without signatureByEndpointKey still gets the offer to VALID. */
    public function test_ingest_offer_without_endpoint_key_signature_stays_valid(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $this->assertSame(IngestOutcome::Valid, $this->pipeline->ingestProduct($product, now: 1000)->outcome);

        $binding = $this->signerEndpointBinding('binding-tanpa-endpoint-sig', 'seller-1', 20, 'endpoint-opaque-id', str_repeat('ee', 32));
        $this->assertNull($binding->signatureByEndpointKey);
        $offer = $this->vendorOffer('offer-tanpa-endpoint-sig', 'seller-1', 20, $binding, 'dlabsos-core');

        $result = $this->pipeline->ingestOffer($offer, $binding, now: 1500);

        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }

    public function test_ingest_offer_before_product_is_quarantined_then_valid_after_reprocess(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');

        // Offer arrives first; the product is not in the local MarketStore yet.
        $result = $this->pipeline->ingestOffer($offer, $binding, now: 1500);
        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $offerRow = StoredVendorOffer::find($offer->offerHash());
        $this->assertNotNull($offerRow);
        $this->assertSame(StoredVendorOffer::VERIFY_QUARANTINED, $offerRow->verify_status);

        // The product follows and is valid.
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $productResult = $this->pipeline->ingestProduct($product, now: 1600);
        $this->assertSame(IngestOutcome::Valid, $productResult->outcome, $productResult->reason ?? '');

        $reprocessed = $this->pipeline->reprocessQuarantine(now: 1700);

        $this->assertTrue(collect($reprocessed)->contains(fn ($r) => $r->eventHash === $offer->offerHash() && $r->outcome === IngestOutcome::Valid));
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }

    public function test_ingest_offer_before_seller_cert_is_quarantined_then_valid_after_reprocess(): void
    {
        // Product is valid first (publisher cert differs from the offer seller).
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);
        $this->assertSame(IngestOutcome::Valid, $this->pipeline->ingestProduct($product, now: 1000)->outcome);

        // Offer from seller-2 arrives; the seller-2 cert is not in the local governance forest yet.
        $binding = $this->signerEndpointBinding('binding-2', 'seller-2', 30, 31, str_repeat('ff', 32));
        $offer = $this->vendorOffer('offer-2', 'seller-2', 30, $binding, 'dlabsos-core');

        $result = $this->pipeline->ingestOffer($offer, $binding, now: 1500);
        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $this->assertSame(StoredVendorOffer::VERIFY_QUARANTINED, StoredVendorOffer::find($offer->offerHash())->verify_status);

        // AuthorityEventStored is faked so the automatic reprocess (real clock) does not clash with the synthetic clock; the listener bridge is tested in CatalogUnlockViaLicenseFeedTest.
        Event::fake([AuthorityEventStored::class]);
        $this->ingestSellerCert('seller-2', 30);
        $reprocessed = $this->pipeline->reprocessQuarantine(now: 1700);

        $this->assertTrue(collect($reprocessed)->contains(fn ($r) => $r->eventHash === $offer->offerHash() && $r->outcome === IngestOutcome::Valid));
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }

    public function test_ingest_offer_with_forged_signature_is_permanently_rejected_and_not_stored(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $this->pipeline->ingestProduct($product, now: 1000);

        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));
        $offer = $this->vendorOffer('offer-3', 'seller-1', 20, $binding, 'dlabsos-core');
        $forged = $offer->withSignature(Canonical::sign($offer->signingBytes(), $this->seedHex(999)));

        $result = $this->pipeline->ingestOffer($forged, $binding, now: 1500);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertNull(StoredVendorOffer::find($forged->offerHash()));
    }

    public function test_ingest_product_duplicate_is_detected(): void
    {
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);
        $this->pipeline->ingestProduct($product, now: 1000);

        $result = $this->pipeline->ingestProduct($product, now: 1000);

        $this->assertSame(IngestOutcome::Duplicate, $result->outcome);
    }
}
