<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Verifier\ChainVerifier;
use App\Plugins\DMarket\Catalog\CatalogVerifyResult;
use App\Plugins\DMarket\Catalog\ProductDefinition;

/** Mirrors `Catalog\CatalogVerifier`; pure and fail-closed (returns `CatalogVerifyResult`, never throws). */
final class PackageVerifier
{
    private const array KNOWN_FORMATS = [
        PackageRelease::FORMAT_PLUGIN_ZIP,
        PackageRelease::FORMAT_WIDGET_ZIP,
    ];

    private const array KNOWN_SOURCE_PROTECTION = [
        PackageRelease::SOURCE_PROTECTION_NONE,
        PackageRelease::SOURCE_PROTECTION_PHP_LOADER_V1,
    ];

    public function __construct(
        private readonly CertResolver $certResolver,
        private readonly RootPolicyResolver $rootPolicies,
    ) {}

    public function verifyRelease(PackageRelease $release, ProductDefinition $product, int $now): CatalogVerifyResult
    {
        if ($release->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('unknown network_id.');
        }

        if (! in_array($release->artifactFormat, self::KNOWN_FORMATS, true)) {
            return CatalogVerifyResult::invalid('unknown artifact_format: '.$release->artifactFormat);
        }

        if (! in_array($release->sourceProtection, self::KNOWN_SOURCE_PROTECTION, true)) {
            return CatalogVerifyResult::invalid('unknown source_protection: '.$release->sourceProtection);
        }

        if ($release->artifactSize <= 0) {
            return CatalogVerifyResult::invalid('artifact_size must be > 0.');
        }

        $certResult = $this->verifySigner($release->releaseSignerCertId, $release->productId, $release, $now);
        if (! $certResult->valid) {
            return $certResult;
        }

        if ($release->productId !== $product->productId) {
            return CatalogVerifyResult::invalid('release product_id does not match the resolved ProductDefinition.');
        }

        return CatalogVerifyResult::ok();
    }

    // the withdrawing cert must scope the release's product_id, else another product's holder could withdraw it
    public function verifyWithdrawal(PackageWithdrawal $withdrawal, PackageRelease $release, int $now): CatalogVerifyResult
    {
        if ($withdrawal->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('unknown network_id.');
        }

        if ($withdrawal->releaseId !== $release->releaseId) {
            return CatalogVerifyResult::invalid('withdrawal release_id does not match the resolved release.');
        }

        return $this->verifySigner($withdrawal->releaseSignerCertId, $release->productId, $withdrawal, $now);
    }

    /**
     * @param  PackageRelease|PackageWithdrawal  $struct  object whose signature is checked
     */
    private function verifySigner(string $certId, string $productId, PackageRelease|PackageWithdrawal $struct, int $now): CatalogVerifyResult
    {
        $cert = $this->certResolver->resolveReleaseSigner($certId);
        if ($cert === null) {
            return CatalogVerifyResult::missing(['cert:'.$certId], 'Release signer cert has not arrived — waiting for governance forest catch-up.');
        }

        if ($this->certResolver->isRevoked($certId)) {
            return CatalogVerifyResult::invalid('Release signer cert is revoked.');
        }

        $policy = $this->rootPolicies->forEpoch($cert->rootEpoch);
        if ($policy === null) {
            return CatalogVerifyResult::invalid("Unknown RootPolicy epoch {$cert->rootEpoch}.");
        }

        if (! ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)) {
            return CatalogVerifyResult::invalid('Release signer cert is not validly root-signed at its claimed epoch.');
        }

        if (! $cert->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Release signer cert is not valid at this time (expired or not yet active).');
        }

        if (! $cert->allowsProduct($productId)) {
            return CatalogVerifyResult::invalid('Release signer cert product_scope does not cover this product_id.');
        }

        if (! $struct->signatureValidFor($struct->signature, $cert->holderPubkey)) {
            return CatalogVerifyResult::invalid('Object signature is invalid for the release signer cert holder_pubkey.');
        }

        return CatalogVerifyResult::ok();
    }
}
