<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Canonical;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Verifikasi `App\Plugins\DMarket\Catalog\CatalogVerifier` (32-market-catalog-and-discovery.md)
 * — pola sama `TrustChainTest`/`LicenseIngestPipelineTest`: root policy + cert
 * di governance forest nyata (via AuthorityIngestPipeline), lalu verifier
 * dipanggil langsung dgn objek ProductDefinition/VendorOffer/SignerEndpointBinding.
 */
class CatalogVerifierTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private CatalogVerifier $verifier;

    private AuthorityIngestPipeline $authorityPipeline;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $certResolver = $this->certResolver();

        $this->authorityPipeline = new AuthorityIngestPipeline($resolver, $certResolver);
        $this->verifier = new CatalogVerifier($certResolver, $resolver);
    }

    /** @param  string[]  $productScope */
    private function ingestCert(string $certId, int $holderSeed, array $capabilities, array $productScope = ['*'], ?array $rootSignatures = null): void
    {
        $template = new OperationalSignerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'],
            $capabilities, $productScope, null, 1000, 999999999, self::ROOT_EPOCH, [],
        );

        $cert = new OperationalSignerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'],
            $capabilities, $productScope, null, 1000, 999999999, self::ROOT_EPOCH,
            $rootSignatures ?? $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );

        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->authorityPipeline->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    // --- verifyProduct ------------------------------------------------

    public function test_verify_product_valid(): void
    {
        $this->ingestCert('publisher-1', 10, [Capability::CatalogPublish->value]);
        $product = $this->productDefinition('dlabsos-core', 'publisher-1', 10);

        $result = $this->verifier->verifyProduct($product, now: 1500);

        $this->assertTrue($result->valid, $result->reason ?? '');
    }

    public function test_verify_product_cert_belum_tiba_jadi_missing(): void
    {
        $product = $this->productDefinition('dlabsos-core', 'cert-belum-ada', 10);

        $result = $this->verifier->verifyProduct($product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertTrue($result->isMissing());
    }

    public function test_verify_product_cert_tanpa_capability_catalog_publish_ditolak(): void
    {
        $this->ingestCert('publisher-2', 11, [Capability::LicenseIssue->value]);
        $product = $this->productDefinition('dlabsos-core', 'publisher-2', 11);

        $result = $this->verifier->verifyProduct($product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertFalse($result->isMissing());
        $this->assertStringContainsString('catalog.publish', $result->reason);
    }

    public function test_verify_product_cert_revoked_ditolak(): void
    {
        $this->ingestCert('publisher-revoked', 13, [Capability::CatalogPublish->value]);
        $product = $this->productDefinition('dlabsos-core', 'publisher-revoked', 13);

        // Kontrol positif: sebelum revoke, product valid.
        $this->assertTrue($this->verifier->verifyProduct($product, now: 1500)->valid);

        // Root revoke cert publisher.
        $revoke = $this->certRevokeEvent('ae-revoke-pub', 'publisher-revoked', 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->authorityPipeline->ingest($revoke)->outcome);

        $result = $this->verifier->verifyProduct($product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertFalse($result->isMissing(), 'cert revoked = ditolak permanen, BUKAN quarantine (missing)');
        $this->assertStringContainsString('revoked', $result->reason);
    }

    public function test_verify_product_signature_dipalsukan_ditolak(): void
    {
        $this->ingestCert('publisher-3', 12, [Capability::CatalogPublish->value]);
        $product = $this->productDefinition('dlabsos-core', 'publisher-3', 12);
        $tampered = $product->withSignature(Canonical::sign($product->signingBytes(), $this->seedHex(999)));

        $result = $this->verifier->verifyProduct($tampered, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('Signature', $result->reason);
    }

    // --- verifyOffer ----------------------------------------------------

    private function baseOfferFixtures(array $productScope = ['*'], ?array $rootSignatures = null): array
    {
        $this->ingestCert('seller-1', 20, [Capability::CatalogPublish->value], $productScope, $rootSignatures);
        $product = $this->productDefinition('dlabsos-core', 'seller-1', 20, availableKinds: ['lifetime', 'subscription'], allowedTermsDays: [30, 365]);
        $binding = $this->signerEndpointBinding('binding-1', 'seller-1', 20, 21, str_repeat('ee', 32));

        return [$product, $binding];
    }

    public function test_verify_offer_valid(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core', kind: 'lifetime');

        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertTrue($result->valid, $result->reason ?? '');
    }

    /**
     * KEPUTUSAN (user, opsi (a)) — `SignerEndpointBinding` cuma
     * butuh signature signer key. `signatureByEndpointKey` absen (null) sama
     * sekali TIDAK menggagalkan `isFullyValid()` ataupun `verifyOffer()` —
     * endpoint key hidup di daemon Rust, tak ada jalur PHP menghasilkannya.
     */
    public function test_verify_offer_valid_walau_binding_tanpa_signature_endpoint_key(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $this->assertNull($binding->signatureByEndpointKey);
        $this->assertTrue($binding->isFullyValid());

        $offer = $this->vendorOffer('offer-tanpa-endpoint-sig', 'seller-1', 20, $binding, 'dlabsos-core', kind: 'lifetime');
        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertTrue($result->valid, $result->reason ?? '');
    }

    public function test_verify_offer_cert_revoked_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $offer = $this->vendorOffer('offer-revoked', 'seller-1', 20, $binding, 'dlabsos-core', kind: 'lifetime');

        // Kontrol positif: sebelum revoke, offer valid.
        $this->assertTrue($this->verifier->verifyOffer($offer, $binding, $product, now: 1500)->valid);

        // Root revoke cert seller.
        $revoke = $this->certRevokeEvent('ae-revoke-seller', 'seller-1', 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->authorityPipeline->ingest($revoke)->outcome);

        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertFalse($result->isMissing(), 'cert revoked = ditolak permanen, BUKAN quarantine (missing)');
        $this->assertStringContainsString('revoked', $result->reason);
    }

    public function test_verify_offer_cert_tidak_root_signed_valid_ditolak(): void
    {
        $bogusRootSignatures = [['key_id' => 'r1', 'signature' => str_repeat('00', 64)]];
        [$product, $binding] = $this->baseOfferFixtures(rootSignatures: $bogusRootSignatures);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');

        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('root-signed', $result->reason);
    }

    public function test_verify_offer_scope_cert_tidak_mencakup_product_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures(productScope: ['produk-lain']);
        $offer = $this->vendorOffer('offer-1', 'seller-1', 20, $binding, 'dlabsos-core');

        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('product_scope', $result->reason);
    }

    public function test_verify_offer_kind_tak_termasuk_available_kinds_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        // Produk hanya menjual lifetime+subscription -- coba offer "trial" (tak dikenal produk ini).
        $offerLifetimeOnlyProduct = $this->productDefinition('produk-lifetime-saja', 'seller-1', 20, availableKinds: ['lifetime']);
        $offer = $this->vendorOffer('offer-2', 'seller-1', 20, $binding, 'produk-lifetime-saja', kind: 'subscription', termDays: 30);

        $result = $this->verifier->verifyOffer($offer, $binding, $offerLifetimeOnlyProduct, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('available_kinds', $result->reason);
    }

    public function test_verify_offer_term_days_tak_termasuk_allowed_terms_days_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $offer = $this->vendorOffer('offer-3', 'seller-1', 20, $binding, 'dlabsos-core', kind: 'subscription', termDays: 999);

        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('allowed_terms_days', $result->reason);
    }

    public function test_verify_offer_expired_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $offer = $this->vendorOffer('offer-4', 'seller-1', 20, $binding, 'dlabsos-core', validFrom: 1000, validUntil: 2000);

        $result = $this->verifier->verifyOffer($offer, $binding, $product, now: 5000);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('tidak berlaku', $result->reason);
    }

    public function test_verify_offer_product_id_tidak_cocok_product_definition_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $offer = $this->vendorOffer('offer-5', 'seller-1', 20, $binding, 'dlabsos-core');

        // Product yang dioper ke verifyOffer BEDA product_id dari yang diklaim offer.
        $otherProduct = $this->productDefinition('produk-lain', 'seller-1', 20);

        $result = $this->verifier->verifyOffer($offer, $binding, $otherProduct, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('product_id', $result->reason);
    }

    public function test_verify_offer_binding_tidak_fully_valid_ditolak(): void
    {
        [$product, $binding] = $this->baseOfferFixtures();
        $tamperedBinding = new SignerEndpointBinding(
            $binding->networkId, $binding->bindingId, $binding->signerCertId, $binding->signerPubkey,
            $binding->endpointId, $binding->encryptionPubkey, $binding->bindingSequence,
            $binding->notBefore, $binding->notAfter,
            str_repeat('00', 64), $binding->signatureByEndpointKey,
        );
        $offer = $this->vendorOffer('offer-6', 'seller-1', 20, $tamperedBinding, 'dlabsos-core');

        $result = $this->verifier->verifyOffer($offer, $tamperedBinding, $product, now: 1500);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('SignerEndpointBinding', $result->reason);
    }
}
