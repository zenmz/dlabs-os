<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Capability;
use App\Licensing\Cert\ReleaseSignerCert;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/** Cert key separation: a `ReleaseSignerCert` living in the shared governance forest must grant no rights on the license/catalog paths. */
class ReleaseSignerSeparationTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private CertResolver $certResolver;

    private CatalogVerifier $catalogVerifier;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $this->certResolver = $this->certResolver();
        $this->catalogVerifier = new CatalogVerifier($this->certResolver, $resolver);

        $cert = $this->releaseSignerCert('rsc-1', 30, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-rsc-1', 1, null, $cert, CertResolver::TYPE_RELEASE_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = (new AuthorityIngestPipeline($resolver, $this->certResolver))->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    public function test_generic_resolve_never_returns_a_release_signer(): void
    {
        $this->assertNull($this->certResolver->resolve('rsc-1'));
    }

    public function test_resolve_release_signer_returns_the_full_cert(): void
    {
        $cert = $this->certResolver->resolveReleaseSigner('rsc-1');

        $this->assertInstanceOf(ReleaseSignerCert::class, $cert);
        $this->assertSame('rsc-1', $cert->certId);
        $this->assertSame([Capability::PackageRelease->value], $cert->payload()['capabilities']);
    }

    public function test_release_signer_cannot_be_catalog_product_publisher(): void
    {
        $product = $this->productDefinition('plugin:foo', 'rsc-1', 30);

        $result = $this->catalogVerifier->verifyProduct($product, now: 1500);

        $this->assertFalse($result->valid);
        // The cert EXISTS in the forest but is invisible to the catalog path, so the result is "awaiting cert" (quarantine).
        $this->assertTrue($result->isMissing());
        $this->assertSame(['cert:rsc-1'], $result->missingRefs);
    }

    public function test_release_signer_cannot_be_offer_seller(): void
    {
        $binding = $this->signerEndpointBinding('bind-1', 'rsc-1', 30, 'endpoint-a', str_repeat('ef', 32));
        $offer = $this->vendorOffer('offer-1', 'rsc-1', 30, $binding, 'plugin:foo');
        $product = $this->productDefinition('plugin:foo', 'publisher-1', 10);

        $result = $this->catalogVerifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertTrue($result->isMissing());
        $this->assertSame(['cert:rsc-1'], $result->missingRefs);
    }
}
