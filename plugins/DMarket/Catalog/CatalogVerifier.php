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

/** Pure, fail-closed catalog verification (returns `CatalogVerifyResult`, never throws); products need an operational cert, offers either operational or reseller. */
final class CatalogVerifier
{
    public function __construct(
        private readonly CertResolver $certResolver,
        private readonly RootPolicyResolver $rootPolicies,
    ) {}

    public function verifyProduct(ProductDefinition $product, int $now): CatalogVerifyResult
    {
        if ($product->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('unknown network_id.');
        }

        $cert = $this->certResolver->resolve($product->publisherCertId);
        if ($cert === null) {
            return CatalogVerifyResult::missing(['cert:'.$product->publisherCertId], 'Publisher cert has not arrived — waiting for governance forest catch-up.');
        }

        if (! $cert instanceof OperationalSignerCert) {
            return CatalogVerifyResult::invalid('ProductDefinition is only valid when published by an operational admin signer (not a reseller).');
        }

        if ($this->certResolver->isRevoked($product->publisherCertId)) {
            return CatalogVerifyResult::invalid('Publisher cert is revoked — its ProductDefinition is no longer verified.');
        }

        $policy = $this->rootPolicies->forEpoch($cert->rootEpoch);
        if ($policy === null) {
            return CatalogVerifyResult::invalid("Unknown RootPolicy epoch {$cert->rootEpoch}.");
        }

        if (! ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)) {
            return CatalogVerifyResult::invalid('Publisher cert is not validly root-signed at its claimed epoch.');
        }

        if (! $cert->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Publisher cert is not valid at this time (expired or not yet active).');
        }

        if (! $cert->hasCapability(Capability::CatalogPublish)) {
            return CatalogVerifyResult::invalid('Publisher cert lacks the catalog.publish capability.');
        }

        if (! $cert->allowsProduct($product->productId)) {
            return CatalogVerifyResult::invalid('Publisher cert product_scope does not cover this product_id.');
        }

        if (! $product->signatureValidFor($product->signature, $cert->holderPubkey)) {
            return CatalogVerifyResult::invalid('ProductDefinition signature is invalid for the publisher cert holder_pubkey.');
        }

        return CatalogVerifyResult::ok();
    }

    public function verifyOffer(VendorOffer $offer, SignerEndpointBinding $binding, ProductDefinition $product, int $now): CatalogVerifyResult
    {
        if ($offer->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('unknown network_id.');
        }

        $cert = $this->certResolver->resolve($offer->sellerCertId);
        if ($cert === null) {
            return CatalogVerifyResult::missing(['cert:'.$offer->sellerCertId], 'Seller cert has not arrived — waiting for governance forest catch-up.');
        }

        if ($this->certResolver->isRevoked($offer->sellerCertId)) {
            return CatalogVerifyResult::invalid('Seller cert is revoked — its VendorOffer is no longer verified.');
        }

        $policy = $this->rootPolicies->forEpoch($cert->rootEpoch);
        if ($policy === null) {
            return CatalogVerifyResult::invalid("Unknown RootPolicy epoch {$cert->rootEpoch}.");
        }

        if (! ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)) {
            return CatalogVerifyResult::invalid('Seller cert is not validly root-signed at its claimed epoch.');
        }

        if (! $cert->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Seller cert is not valid at this time (expired or not yet active).');
        }

        if ($cert instanceof OperationalSignerCert && ! $cert->hasCapability(Capability::CatalogPublish)) {
            return CatalogVerifyResult::invalid('Seller cert (operational admin) lacks the catalog.publish capability.');
        }

        if (! $cert->allowsProduct($offer->productId)) {
            return CatalogVerifyResult::invalid('Seller cert product_scope does not cover the offer product_id.');
        }

        if ($cert instanceof ResellerCert) {
            if (! $cert->allowsKind($offer->kind)) {
                return CatalogVerifyResult::invalid('Offer kind is outside the reseller cert allowed_kinds.');
            }
            if ($offer->termDays !== null && $cert->maxSubscriptionDays !== null && $offer->termDays > $cert->maxSubscriptionDays) {
                return CatalogVerifyResult::invalid('Offer term_days exceeds the reseller cert max_subscription_days.');
            }
        }

        if ($this->certResolver->holderPubkey($cert) !== $offer->sellerSignerPubkey) {
            return CatalogVerifyResult::invalid('Offer seller_signer_pubkey does not match the seller cert holder_pubkey.');
        }

        if (! $offer->signatureValidFor($offer->signature, $offer->sellerSignerPubkey)) {
            return CatalogVerifyResult::invalid('VendorOffer signature is invalid for seller_signer_pubkey.');
        }

        if (! $offer->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Offer is not valid now (expired or not yet started).');
        }

        if (! $binding->isFullyValid()) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding is invalid (signature_by_signer_key failed).');
        }

        if ($binding->signerPubkey !== $offer->sellerSignerPubkey) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding signer_pubkey does not match the offer seller_signer_pubkey.');
        }

        if ($binding->endpointId !== $offer->sellerEndpointId) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding endpoint_id does not match the offer seller_endpoint_id.');
        }

        if ($binding->encryptionPubkey !== $offer->sellerEncryptionPubkey) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding encryption_pubkey does not match the offer seller_encryption_pubkey.');
        }

        if ($binding->contentHash() !== $offer->signerEndpointBindingHash) {
            return CatalogVerifyResult::invalid('Offer signer_endpoint_binding_hash does not match the attached binding.');
        }

        if (! $binding->isValidAt($now)) {
            return CatalogVerifyResult::invalid('SignerEndpointBinding is not valid at this time.');
        }

        if ($offer->productId !== $product->productId) {
            return CatalogVerifyResult::invalid('Offer product_id does not match the resolved ProductDefinition.');
        }

        if (! $product->isActive()) {
            return CatalogVerifyResult::invalid('ProductDefinition is retired — no new offers may be verified.');
        }

        if (! $product->allowsKind($offer->kind)) {
            return CatalogVerifyResult::invalid('Offer kind is not in the ProductDefinition available_kinds.');
        }

        if (! $product->allowsTermDays($offer->termDays)) {
            return CatalogVerifyResult::invalid('Offer term_days is not in the ProductDefinition allowed_terms_days.');
        }

        return CatalogVerifyResult::ok();
    }
}
