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

/**
 * `CatalogIngestPipeline` (32-market-catalog-and-discovery.md) — offer/product
 * yang butuh rujukan belum tiba (cert/produk) di-QUARANTINE (bukan ditolak
 * permanen), lalu `reprocessQuarantine()` menyembuhkannya begitu rujukan
 * datang — pola sama `LicenseIngestPipelineTest::test_g2_4_*`/`test_g2_7_*`.
 */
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

    public function test_ingest_product_valid_langsung_tersimpan(): void
    {
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);

        $result = $this->pipeline->ingestProduct($product, now: 1500);

        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
        $row = StoredProductDefinition::find($product->contentHash());
        $this->assertNotNull($row);
        $this->assertSame(StoredProductDefinition::VERIFY_VALID, $row->verify_status);
    }

    /** Opsi (a) — binding tanpa signatureByEndpointKey tetap membawa offer sampai VALID (bukan quarantine/ditolak). */
    public function test_ingest_offer_tanpa_signature_endpoint_key_tetap_valid(): void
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

    public function test_ingest_offer_sebelum_product_ada_jadi_quarantine_lalu_valid_setelah_reprocess(): void
    {
        $this->ingestSellerCert('seller-1', 20);
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');

        // Offer tiba duluan -- product belum ada di MarketStore lokal.
        $result = $this->pipeline->ingestOffer($offer, $binding, now: 1500);
        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $offerRow = StoredVendorOffer::find($offer->offerHash());
        $this->assertNotNull($offerRow);
        $this->assertSame(StoredVendorOffer::VERIFY_QUARANTINED, $offerRow->verify_status);

        // Product menyusul tiba + valid.
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20);
        $productResult = $this->pipeline->ingestProduct($product, now: 1600);
        $this->assertSame(IngestOutcome::Valid, $productResult->outcome, $productResult->reason ?? '');

        $reprocessed = $this->pipeline->reprocessQuarantine(now: 1700);

        $this->assertTrue(collect($reprocessed)->contains(fn ($r) => $r->eventHash === $offer->offerHash() && $r->outcome === IngestOutcome::Valid));
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }

    public function test_ingest_offer_sebelum_cert_seller_tiba_jadi_quarantine_lalu_valid_setelah_reprocess(): void
    {
        // Product duluan valid (publisher beda cert dari seller offer).
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);
        $this->assertSame(IngestOutcome::Valid, $this->pipeline->ingestProduct($product, now: 1000)->outcome);

        // Offer seller-2 tiba -- cert seller-2 BELUM ada di governance forest lokal.
        $binding = $this->signerEndpointBinding('binding-2', 'seller-2', 30, 31, str_repeat('ff', 32));
        $offer = $this->vendorOffer('offer-2', 'seller-2', 30, $binding, 'dlabsos-core');

        $result = $this->pipeline->ingestOffer($offer, $binding, now: 1500);
        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $this->assertSame(StoredVendorOffer::VERIFY_QUARANTINED, StoredVendorOffer::find($offer->offerHash())->verify_status);

        // Cert seller-2 menyusul tiba via catch-up governance forest. Uji ini
        // soal PIPELINE-nya, bukan wiring listener: `AuthorityEventStored`
        // di-fake supaya reprocess otomatis (yang memakai jam NYATA) tak
        // menabrak jam sintetis di sini. Jembatan listener-nya diuji tersendiri
        // di CatalogUnlockViaLicenseFeedTest.
        Event::fake([AuthorityEventStored::class]);
        $this->ingestSellerCert('seller-2', 30);
        $reprocessed = $this->pipeline->reprocessQuarantine(now: 1700);

        $this->assertTrue(collect($reprocessed)->contains(fn ($r) => $r->eventHash === $offer->offerHash() && $r->outcome === IngestOutcome::Valid));
        $this->assertSame(StoredVendorOffer::VERIFY_VALID, StoredVendorOffer::find($offer->offerHash())->verify_status);
    }

    public function test_ingest_offer_signature_dipalsukan_ditolak_permanen_tak_tersimpan(): void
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

    public function test_ingest_product_duplicate_terdeteksi(): void
    {
        $this->ingestSellerCert('publisher-1', 10);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);
        $this->pipeline->ingestProduct($product, now: 1000);

        $result = $this->pipeline->ingestProduct($product, now: 1000);

        $this->assertSame(IngestOutcome::Duplicate, $result->outcome);
    }
}
