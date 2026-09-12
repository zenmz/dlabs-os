<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Verifier\ChainVerifier;
use App\Plugins\DMarket\Catalog\CatalogVerifyResult;
use App\Plugins\DMarket\Catalog\ProductDefinition;

/**
 * Verifikasi release package signed (40-package-delivery.md) — pola identik
 * `Catalog\CatalogVerifier`: resolve cert → cek revocation → root-signed
 * threshold → validity window → product_scope → signature objek → cocok
 * `ProductDefinition` terverifikasi. Pure & fail-closed (kembalikan
 * `CatalogVerifyResult`, TIDAK throw).
 *
 * Cert release DI-RESOLVE lewat `CertResolver::resolveReleaseSigner()`, BUKAN
 * `resolve()` — jalur sengaja dipisah supaya cert operational/reseller tak
 * pernah bisa menandatangani release dan sebaliknya (key separation,
 * 40-package-delivery.md). Capability `package.release` melekat implisit pada
 * tipe cert-nya, jadi tak ada pengecekan capability string terpisah di sini.
 */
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
            return CatalogVerifyResult::invalid('network_id tidak dikenal.');
        }

        if (! in_array($release->artifactFormat, self::KNOWN_FORMATS, true)) {
            return CatalogVerifyResult::invalid('artifact_format tidak dikenal: '.$release->artifactFormat);
        }

        if (! in_array($release->sourceProtection, self::KNOWN_SOURCE_PROTECTION, true)) {
            return CatalogVerifyResult::invalid('source_protection tidak dikenal: '.$release->sourceProtection);
        }

        if ($release->artifactSize <= 0) {
            return CatalogVerifyResult::invalid('artifact_size wajib > 0.');
        }

        $certResult = $this->verifySigner($release->releaseSignerCertId, $release->productId, $release, $now);
        if (! $certResult->valid) {
            return $certResult;
        }

        if ($release->productId !== $product->productId) {
            return CatalogVerifyResult::invalid('product_id release tidak cocok ProductDefinition yang di-resolve.');
        }

        return CatalogVerifyResult::ok();
    }

    /**
     * Withdrawal diverifikasi terhadap release yang ditariknya — cert penarik
     * WAJIB punya scope atas product_id release itu (kalau tidak, pemegang cert
     * produk lain bisa menarik release milik orang lain).
     */
    public function verifyWithdrawal(PackageWithdrawal $withdrawal, PackageRelease $release, int $now): CatalogVerifyResult
    {
        if ($withdrawal->networkId !== DomainSeparation::NETWORK_ID) {
            return CatalogVerifyResult::invalid('network_id tidak dikenal.');
        }

        if ($withdrawal->releaseId !== $release->releaseId) {
            return CatalogVerifyResult::invalid('release_id withdrawal tidak cocok release yang di-resolve.');
        }

        return $this->verifySigner($withdrawal->releaseSignerCertId, $release->productId, $withdrawal, $now);
    }

    /**
     * Langkah cert bersama release & withdrawal.
     *
     * @param  PackageRelease|PackageWithdrawal  $struct  objek yang signature-nya dicek
     */
    private function verifySigner(string $certId, string $productId, PackageRelease|PackageWithdrawal $struct, int $now): CatalogVerifyResult
    {
        $cert = $this->certResolver->resolveReleaseSigner($certId);
        if ($cert === null) {
            return CatalogVerifyResult::missing(['cert:'.$certId], 'Release signer cert belum tiba — menunggu catch-up governance forest.');
        }

        if ($this->certResolver->isRevoked($certId)) {
            return CatalogVerifyResult::invalid('Cert release signer sudah revoked.');
        }

        $policy = $this->rootPolicies->forEpoch($cert->rootEpoch);
        if ($policy === null) {
            return CatalogVerifyResult::invalid("RootPolicy epoch {$cert->rootEpoch} tidak dikenal.");
        }

        if (! ChainVerifier::verifyRootSigned($policy, $cert, $cert->rootEpoch, $cert->rootSignatures)) {
            return CatalogVerifyResult::invalid('Cert release signer tidak root-signed valid pada epoch klaimnya.');
        }

        if (! $cert->isValidAt($now)) {
            return CatalogVerifyResult::invalid('Cert release signer sudah tidak berlaku pada waktu ini (kadaluarsa/belum aktif).');
        }

        if (! $cert->allowsProduct($productId)) {
            return CatalogVerifyResult::invalid('product_scope cert release signer tidak mencakup product_id ini.');
        }

        if (! $struct->signatureValidFor($struct->signature, $cert->holderPubkey)) {
            return CatalogVerifyResult::invalid('Signature objek tidak valid terhadap holder_pubkey cert release signer.');
        }

        return CatalogVerifyResult::ok();
    }
}
