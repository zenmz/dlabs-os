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

/**
 * Revocation berlaku SESUDAH artefak terlanjur valid, bukan cuma saat ingest.
 *
 * `CatalogVerifier` menolak cert ter-revoke saat verifikasi, tapi baris yang
 * sudah `verify_status=valid` tak otomatis dinilai ulang — tanpa lapis
 * tambahan, offer dari cert yang dicabut BELAKANGAN tetap tampil di
 * storefront dan tetap bisa dipesan. Dua lapis yang diuji di sini:
 *   1. sapu-bersih saat `cert-revoke` tersimpan (CertRevoked → PurgeRevokedCertArtifacts)
 *   2. gerbang baca di `MarketStore` (jaga-jaga kalau ada jalur revoke yang luput dari sapu)
 */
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

    /** Product + offer valid dari `publisher-1`/`seller-1`; kembalikan [product, offer]. */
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

        // Kontrol positif: sebelum revoke, offer & product memang terlihat.
        $this->assertNotNull($this->store->verifiedOfferById('offer-1'));
        $this->assertCount(1, $this->store->verifiedProducts());

        return [$product, $offer];
    }

    public function test_revoke_cert_seller_menghapus_offer_yang_sudah_valid(): void
    {
        [, $offer] = $this->seedKatalogValid();

        $this->revoke('seller-1');

        $this->assertNull(StoredVendorOffer::find($offer->offerHash()), 'baris offer harus tersapu, bukan sekadar tersembunyi');
        $this->assertNull($this->store->verifiedOfferById('offer-1'));
        $this->assertNull($this->store->verifiedOfferByHash($offer->offerHash()));
        $this->assertSame([], $this->store->offersForProduct('dlabsos-core', now: 1500));
        $this->assertSame(0, $this->store->statusSummary()['offers_valid']);

        // Produk publisher lain tak ikut terseret.
        $this->assertCount(1, $this->store->verifiedProducts());
    }

    public function test_revoke_cert_publisher_menghapus_product_yang_sudah_valid(): void
    {
        [$product] = $this->seedKatalogValid();

        $this->revoke('publisher-1');

        $this->assertNull(StoredProductDefinition::find($product->contentHash()));
        $this->assertNull($this->store->verifiedProduct('dlabsos-core'));
        $this->assertSame([], $this->store->verifiedProducts());
        $this->assertSame(0, $this->store->statusSummary()['products_valid']);
    }

    /** Baris quarantined dari cert yang dicabut ikut disapu — ia tak akan pernah sembuh. */
    public function test_revoke_menyapu_juga_baris_quarantined_dari_cert_itu(): void
    {
        $this->ingestCert('seller-1', 20);

        // Offer tiba sebelum product-nya ada → quarantined.
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');
        $this->assertSame(IngestOutcome::Quarantined, $this->pipeline->ingestOffer($offer, $binding, now: 1500)->outcome);

        $this->revoke('seller-1');

        $this->assertNull(StoredVendorOffer::find($offer->offerHash()));
    }

    /**
     * Lapis kedua: baris valid yang muncul TANPA lewat sapu (mensimulasikan jalur
     * revoke yang belum terpikir) tetap tak boleh keluar dari `verified*()`.
     */
    public function test_gerbang_baca_menyaring_cert_revoked_walau_baris_lolos_sapu(): void
    {
        [$product, $offer] = $this->seedKatalogValid();
        $productRow = StoredProductDefinition::find($product->contentHash())->toArray();
        $offerRow = StoredVendorOffer::find($offer->offerHash())->toArray();

        $this->revoke('seller-1');
        $this->revoke('publisher-1');

        // Sisipkan ulang baris valid persis seperti sebelum sapu.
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

    /** Cert lain tak boleh ikut kena — sapu harus per-cert_id, bukan borongan. */
    public function test_cert_lain_tidak_ikut_tersapu(): void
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
