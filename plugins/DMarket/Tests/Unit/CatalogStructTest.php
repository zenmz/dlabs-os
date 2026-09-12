<?php

namespace App\Plugins\DMarket\Tests\Unit;

use App\Licensing\Canonical;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Plugins\DMarket\Catalog\ProductDefinition;
use App\Plugins\DMarket\Catalog\VendorOffer;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Tests\TestCase;

/** Round-trip signing + toArray()/fromArray() struct katalog signed (32-market-catalog-and-discovery.md), pola OrderWireObjectsTest. */
class CatalogStructTest extends TestCase
{
    use BuildsCatalogFixtures;

    private function seedHex(int $n): string
    {
        return str_pad(dechex($n), 64, '0', STR_PAD_LEFT);
    }

    private function productDefinition(): ProductDefinition
    {
        return new ProductDefinition(
            networkId: 'dlabsos-production-v1',
            productId: 'dlabsos-core',
            displayName: 'DLabsOS Core',
            description: 'Aktivasi OS inti',
            availableKinds: ['lifetime', 'subscription'],
            allowedTermsDays: [30, 365],
            minKernel: '0.0.0',
            maxKernel: null,
            termsVersion: 'v1',
            termsHash: str_repeat('te', 32),
            status: ProductDefinition::STATUS_ACTIVE,
            catalogVersion: 1,
            publishedAt: 1000,
            publisherCertId: 'publisher-1',
        );
    }

    public function test_product_definition_sign_verify_round_trip(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(1));
        $unsigned = $this->productDefinition();
        $signed = $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex(1)));

        $this->assertTrue($signed->signatureValidFor($signed->signature, $keypair['public_hex']));

        $roundTrip = ProductDefinition::fromArray($signed->toArray());
        $this->assertEquals($signed->payload(), $roundTrip->payload());
        $this->assertSame($signed->contentHash(), $roundTrip->contentHash());
        $this->assertTrue($roundTrip->signatureValidFor($roundTrip->signature, $keypair['public_hex']));
    }

    public function test_product_definition_tolak_signature_dipalsukan(): void
    {
        $otherKeypair = Canonical::keypairFromSeed($this->seedHex(2));
        $unsigned = $this->productDefinition();
        $signed = $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex(1)));

        $this->assertFalse($signed->signatureValidFor($signed->signature, $otherKeypair['public_hex']));
    }

    public function test_content_hash_kanonik_dan_stabil_tanpa_signature(): void
    {
        $unsigned = $this->productDefinition();
        $signed = $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex(1)));

        // contentHash() hanya menghitung payload() (TANPA signature) — sign ulang atau
        // objek unsigned harus punya hash sama, dan hash stabil dipanggil berkali-kali.
        $this->assertSame($unsigned->contentHash(), $signed->contentHash());
        $this->assertSame($signed->contentHash(), $signed->contentHash());
    }

    private function offerBinding(): SignerEndpointBinding
    {
        $signerPubkey = Canonical::keypairFromSeed($this->seedHex(10))['public_hex'];
        $endpointPubkey = Canonical::keypairFromSeed($this->seedHex(11))['public_hex'];

        $unsigned = new SignerEndpointBinding(
            networkId: 'dlabsos-production-v1',
            bindingId: 'binding-1',
            signerCertId: 'seller-1',
            signerPubkey: $signerPubkey,
            endpointId: $endpointPubkey,
            encryptionPubkey: str_repeat('ee', 32),
            bindingSequence: 1,
            notBefore: 1000,
            notAfter: 999999999,
            signatureBySignerKey: '',
            signatureByEndpointKey: '',
        );
        $bytes = $unsigned->signingBytes();

        return new SignerEndpointBinding(
            networkId: 'dlabsos-production-v1',
            bindingId: 'binding-1',
            signerCertId: 'seller-1',
            signerPubkey: $signerPubkey,
            endpointId: $endpointPubkey,
            encryptionPubkey: str_repeat('ee', 32),
            bindingSequence: 1,
            notBefore: 1000,
            notAfter: 999999999,
            signatureBySignerKey: Canonical::sign($bytes, $this->seedHex(10)),
            signatureByEndpointKey: Canonical::sign($bytes, $this->seedHex(11)),
        );
    }

    public function test_vendor_offer_sign_verify_round_trip(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(10));
        $binding = $this->offerBinding();

        $unsigned = new VendorOffer(
            networkId: 'dlabsos-production-v1',
            offerId: 'offer-1',
            sellerSignerPubkey: $keypair['public_hex'],
            sellerCertId: 'seller-1',
            signerEndpointBindingHash: $binding->contentHash(),
            sellerEndpointId: $binding->endpointId,
            sellerEncryptionPubkey: $binding->encryptionPubkey,
            productId: 'dlabsos-core',
            kind: 'lifetime',
            termDays: null,
            currency: 'idr',
            amountMinor: 10000,
            validFrom: 1000,
            validUntil: 999999999,
            note: null,
        );
        $signed = $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex(10)));

        $this->assertTrue($signed->signatureValidFor($signed->signature, $keypair['public_hex']));
        $this->assertSame($signed->contentHash(), $signed->offerHash());

        $roundTrip = VendorOffer::fromArray($signed->toArray());
        $this->assertEquals($signed->payload(), $roundTrip->payload());
        $this->assertSame($signed->offerHash(), $roundTrip->offerHash());
        $this->assertTrue($roundTrip->signatureValidFor($roundTrip->signature, $keypair['public_hex']));
    }

    public function test_vendor_offer_is_valid_at_menghormati_window(): void
    {
        $binding = $this->offerBinding();
        $offer = new VendorOffer(
            networkId: 'dlabsos-production-v1', offerId: 'offer-1',
            sellerSignerPubkey: Canonical::keypairFromSeed($this->seedHex(10))['public_hex'],
            sellerCertId: 'seller-1', signerEndpointBindingHash: $binding->contentHash(),
            sellerEndpointId: $binding->endpointId, sellerEncryptionPubkey: $binding->encryptionPubkey,
            productId: 'dlabsos-core', kind: 'lifetime', termDays: null, currency: 'idr',
            amountMinor: 10000, validFrom: 1000, validUntil: 2000, note: null,
        );

        $this->assertTrue($offer->isValidAt(1500));
        $this->assertFalse($offer->isValidAt(999));
        $this->assertFalse($offer->isValidAt(2001));
    }
}
