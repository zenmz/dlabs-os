<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Capability;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Catalog\MarketStore;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/** Revocation must apply after an artifact is already valid: a sweep on `cert-revoke` plus a read gate in `MarketStore`. */
class CatalogRevocationSweepTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private CatalogIngestPipeline $pipeline;

    private AuthorityIngestPipeline $authorityPipeline;

    private MarketStore $store;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $certResolver = $this->certResolver();

        $this->authorityPipeline = new AuthorityIngestPipeline($resolver, $certResolver);
        $this->pipeline = new CatalogIngestPipeline(new CatalogVerifier($certResolver, $resolver));
        $this->store = new MarketStore($this->pipeline, $certResolver);
    }

    private function ingestCert(string $certId, int $holderSeed): void
    {
        $cert = $this->operationalCert($certId, $holderSeed, [Capability::CatalogPublish->value], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->authorityPipeline->ingest($event)->outcome);
    }

    private function revoke(string $certId): void
    {
        $revoke = $this->certRevokeEvent('ae-revoke-'.$certId, $certId, 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->authorityPipeline->ingest($revoke);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    /** Valid product + offer from `publisher-1`/`seller-1`; returns [product, offer]. */
    private function seedKatalogValid(): array
    {
        $this->ingestCert('publisher-1', 10);
        $this->ingestCert('seller-1', 20);

        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);
        $this->assertSame(IngestOutcome::Valid, $this->pipeline->ingestProduct($product, now: 1000)->outcome);

        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');
        $result = $this->pipeline->ingestOffer($offer, $binding, now: 1500);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        // Positive control: before revoke, offer & product are visible.
        $this->assertNotNull($this->store->verifiedOfferById('offer-1'));
        $this->assertCount(1, $this->store->verifiedProducts());

        return [$product, $offer];
    }

    public function test_revoking_seller_cert_removes_already_valid_offer(): void
    {
        [, $offer] = $this->seedKatalogValid();

        $this->revoke('seller-1');

        $this->assertNull(StoredVendorOffer::find($offer->offerHash()), 'the offer row must be swept, not merely hidden');
        $this->assertNull($this->store->verifiedOfferById('offer-1'));
        $this->assertNull($this->store->verifiedOfferByHash($offer->offerHash()));
        $this->assertSame([], $this->store->offersForProduct('dlabsos-core', now: 1500));
        $this->assertSame(0, $this->store->statusSummary()['offers_valid']);

        // Another publisher's product is unaffected.
        $this->assertCount(1, $this->store->verifiedProducts());
    }

    public function test_revoking_publisher_cert_removes_already_valid_product(): void
    {
        [$product] = $this->seedKatalogValid();

        $this->revoke('publisher-1');

        $this->assertNull(StoredProductDefinition::find($product->contentHash()));
        $this->assertNull($this->store->verifiedProduct('dlabsos-core'));
        $this->assertSame([], $this->store->verifiedProducts());
        $this->assertSame(0, $this->store->statusSummary()['products_valid']);
    }

    /** Quarantined rows of a revoked cert are swept too; they can never heal. */
    public function test_revoke_also_sweeps_quarantined_rows_of_that_cert(): void
    {
        $this->ingestCert('seller-1', 20);

        // Offer arrives before its product -> quarantined.
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');
        $this->assertSame(IngestOutcome::Quarantined, $this->pipeline->ingestOffer($offer, $binding, now: 1500)->outcome);

        $this->revoke('seller-1');

        $this->assertNull(StoredVendorOffer::find($offer->offerHash()));
    }

    /** Second layer: a valid row that bypassed the sweep must still not leave `verified*()`. */
    public function test_read_gate_filters_revoked_cert_even_if_row_escaped_sweep(): void
    {
        [$product, $offer] = $this->seedKatalogValid();
        $productRow = StoredProductDefinition::find($product->contentHash())->toArray();
        $offerRow = StoredVendorOffer::find($offer->offerHash())->toArray();

        $this->revoke('seller-1');
        $this->revoke('publisher-1');

        // Reinsert the valid row exactly as before the sweep.
        StoredProductDefinition::query()->create($productRow);
        StoredVendorOffer::query()->create($offerRow);
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);

        $this->assertNull($this->store->verifiedOfferById('offer-1'));
        $this->assertNull($this->store->verifiedOfferByHash($offer->offerHash()));
        $this->assertSame([], $this->store->offersForProduct('dlabsos-core', now: 1500));
        $this->assertNull($this->store->verifiedProduct('dlabsos-core'));
        $this->assertSame([], $this->store->verifiedProducts());
        $this->assertSame(0, $this->store->statusSummary()['offers_valid']);
        $this->assertSame(0, $this->store->statusSummary()['products_valid']);
    }

    /** Other certs must not be hit: the sweep is per cert_id. */
    public function test_other_certs_are_not_swept(): void
    {
        $this->seedKatalogValid();
        $this->ingestCert('seller-2', 30);

        $binding = $this->signerEndpointBinding('binding-2', 'seller-2', 30, 31, str_repeat('ff', 32));
        $offer2 = $this->vendorOffer('offer-2', 'seller-2', 30, $binding, 'dlabsos-core');
        $this->assertSame(IngestOutcome::Valid, $this->pipeline->ingestOffer($offer2, $binding, now: 1500)->outcome);

        $this->revoke('seller-1');

        $this->assertNull($this->store->verifiedOfferById('offer-1'));
        $this->assertNotNull($this->store->verifiedOfferById('offer-2'));
        $this->assertSame(1, $this->store->statusSummary()['offers_valid']);
    }
}
