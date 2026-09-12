<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Verifier\ChainVerifier;

/**
 * Verifikasi katalog signed (32-market-catalog-and-discovery.md): resolve
 * cert publisher/seller via `CertResolver` → cek cert BELUM di-revoke
 * (`CertResolver::isRevoked()`, sumber sama `LicenseIngestPipeline`) →
 * root-signed threshold via `ChainVerifier::verifyRootSigned()` →
 * capability/scope/kind/term →
 * signature objek itu sendiri → (offer only) `SignerEndpointBinding` cocok
 * (satu signature signer-key, lihat opsi (a) di docblock
 * `SignerEndpointBinding`) → belum expired → cocok `ProductDefinition` yang
 * sudah terverifikasi. Setiap method pure & fail-closed (kembalikan
 * `CatalogVerifyResult`, TIDAK throw) — pola sama `ChainVerifier`/
 * `LicenseIngestPipeline`.
 *
 * `ProductDefinition` HANYA sah dari `OperationalSignerCert` (produk
 * authoritative, bukan hak reseller). `VendorOffer` sah dari KEDUA jenis
 * cert — operational admin (MVP `dlabsos-core`) ATAU reseller (hak jual
 * melekat pada keberadaan `ResellerCert` itu sendiri dalam scope-nya, pola
 * identik `ChainVerifier::verifyIssuerAuthorizedForAction()` utk reseller).
 */
final class CatalogVerifier
{
    public function __construct(
        private readonly CertResolver $certResolver,
        private readonly RootPolicyResolver $rootPolicies,
    ) {}

    public function verifyProduct(ProductDefinition $product, int $now): CatalogVerifyResult
    {
        if ($product->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('network_id tidak dikenal.');
        }

        $cert = $this->certResolver->resolve($product->publisherCertId);
        if ($cert === null) {
            return CatalogVerifyResult::missing(['cert:'.$product->publisherCertId], 'Publisher cert belum tiba — menunggu catch-up governance forest.');
        }

        if (! $cert instanceof OperationalSignerCert) {
            return CatalogVerifyResult::invalid('ProductDefinition hanya sah diterbitkan operational admin signer (bukan reseller).');
        }

        if ($this->certResolver->isRevoked($product->publisherCertId)) {
            return CatalogVerifyResult::invalid('Cert publisher sudah revoked — ProductDefinition-nya tidak lagi terverifikasi.');
        }

        $policy = $this->rootPolicies->forEpoch($cert->rootEpoch);
        if ($policy === null) {
            return CatalogVerifyResult::invalid("RootPolicy epoch {$cert->rootEpoch} tidak dikenal.");
        }

        if (! ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)) {
            return CatalogVerifyResult::invalid('Cert publisher tidak root-signed valid pada epoch klaimnya.');
        }

        if (! $cert->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Cert publisher sudah tidak berlaku pada waktu ini (kadaluarsa/belum aktif).');
        }

        if (! $cert->hasCapability(Capability::CatalogPublish)) {
            return CatalogVerifyResult::invalid('Cert publisher tidak punya capability catalog.publish.');
        }

        if (! $cert->allowsProduct($product->productId)) {
            return CatalogVerifyResult::invalid('product_scope cert publisher tidak mencakup product_id ini.');
        }

        if (! $product->signatureValidFor($product->signature, $cert->holderPubkey)) {
            return CatalogVerifyResult::invalid('Signature ProductDefinition tidak valid terhadap holder_pubkey cert publisher.');
        }

        return CatalogVerifyResult::ok();
    }

    public function verifyOffer(VendorOffer $offer, SignerEndpointBinding $binding, ProductDefinition $product, int $now): CatalogVerifyResult
    {
        if ($offer->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('network_id tidak dikenal.');
        }

        $cert = $this->certResolver->resolve($offer->sellerCertId);
        if ($cert === null) {
            return CatalogVerifyResult::missing(['cert:'.$offer->sellerCertId], 'Seller cert belum tiba — menunggu catch-up governance forest.');
        }

        if ($this->certResolver->isRevoked($offer->sellerCertId)) {
            return CatalogVerifyResult::invalid('Cert seller sudah revoked — VendorOffer-nya tidak lagi terverifikasi.');
        }

        $policy = $this->rootPolicies->forEpoch($cert->rootEpoch);
        if ($policy === null) {
            return CatalogVerifyResult::invalid("RootPolicy epoch {$cert->rootEpoch} tidak dikenal.");
        }

        if (! ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)) {
            return CatalogVerifyResult::invalid('Cert seller tidak root-signed valid pada epoch klaimnya.');
        }

        if (! $cert->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Cert seller sudah tidak berlaku pada waktu ini (kadaluarsa/belum aktif).');
        }

        if ($cert instanceof OperationalSignerCert && ! $cert->hasCapability(Capability::CatalogPublish)) {
            return CatalogVerifyResult::invalid('Cert seller (operational admin) tidak punya capability catalog.publish.');
        }

        if (! $cert->allowsProduct($offer->productId)) {
            return CatalogVerifyResult::invalid('product_scope cert seller tidak mencakup product_id offer ini.');
        }

        if ($cert instanceof ResellerCert) {
            if (! $cert->allowsKind($offer->kind)) {
                return CatalogVerifyResult::invalid('kind offer di luar allowed_kinds cert reseller.');
            }
            if ($offer->termDays !== null && $cert->maxSubscriptionDays !== null && $offer->termDays > $cert->maxSubscriptionDays) {
                return CatalogVerifyResult::invalid('term_days offer melebihi max_subscription_days cert reseller.');
            }
        }

        if ($this->certResolver->holderPubkey($cert) !== $offer->sellerSignerPubkey) {
            return CatalogVerifyResult::invalid('seller_signer_pubkey offer tidak cocok holder_pubkey cert seller.');
        }

        if (! $offer->signatureValidFor($offer->signature, $offer->sellerSignerPubkey)) {
            return CatalogVerifyResult::invalid('Signature VendorOffer tidak valid terhadap seller_signer_pubkey.');
        }

        if (! $offer->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Offer sudah tidak berlaku (expired atau belum mulai).');
        }

        if (! $binding->isFullyValid()) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding tidak valid (signature_by_signer_key gagal).');
        }

        if ($binding->signerPubkey !== $offer->sellerSignerPubkey) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding signer_pubkey tidak cocok seller_signer_pubkey offer.');
        }

        if ($binding->endpointId !== $offer->sellerEndpointId) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding endpoint_id tidak cocok seller_endpoint_id offer.');
        }

        if ($binding->encryptionPubkey !== $offer->sellerEncryptionPubkey) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding encryption_pubkey tidak cocok seller_encryption_pubkey offer.');
        }

        if ($binding->contentHash() !== $offer->signerEndpointBindingHash) {
            return CatalogVerifyResult::invalid('signer_endpoint_binding_hash offer tidak cocok binding yang terlampir.');
        }

        if (! $binding->isValidAt($now)) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding sudah tidak berlaku pada waktu ini.');
        }

        if ($offer->productId !== $product->productId) {
            return CatalogVerifyResult::invalid('product_id offer tidak cocok ProductDefinition yang di-resolve.');
        }

        if (! $product->isActive()) {
            return CatalogVerifyResult::invalid('ProductDefinition sudah retired — tidak boleh ada offer baru terverifikasi.');
        }

        if (! $product->allowsKind($offer->kind)) {
            return CatalogVerifyResult::invalid('kind offer tidak termasuk available_kinds ProductDefinition.');
        }

        if (! $product->allowsTermDays($offer->termDays)) {
            return CatalogVerifyResult::invalid('term_days offer tidak termasuk allowed_terms_days ProductDefinition.');
        }

        return CatalogVerifyResult::ok();
    }
}
