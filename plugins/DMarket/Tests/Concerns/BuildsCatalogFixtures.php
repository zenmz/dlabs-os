<?php

namespace App\Plugins\DMarket\Tests\Concerns;

use App\Licensing\Canonical;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Plugins\DMarket\Catalog\ProductDefinition;
use App\Plugins\DMarket\Catalog\VendorOffer;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageWithdrawal;

/**
 * Bahan uji katalog & rilis — milik paket ini, bukan core.
 *
 * Dipecah dari `Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures` saat
 * katalog/paket pindah ke sini: helper core tak boleh merakit objek milik paket
 * yang bisa saja tak terpasang.
 *
 * WAJIB dipakai BERSAMA `BuildsLicenseFixtures` — builder di sini memanggil
 * `seedHex()`/`keypair()` dari sana, dan cert penandatangannya juga dirakit di
 * sana.
 */
trait BuildsCatalogFixtures
{
    protected function packageRelease(
        string $releaseId, string $productId, string $signerCertId, int $signerHolderSeed,
        string $version = '1.0.0', string $platform = PackageRelease::PLATFORM_ANY, int $issuedAt = 1500,
    ): PackageRelease {
        $unsigned = new PackageRelease(
            'dlabsos-production-v1', $releaseId, $productId, $version,
            str_repeat('ab', 32), 4096, PackageRelease::FORMAT_PLUGIN_ZIP, $platform,
            '0.0.0', null, str_repeat('cd', 32), PackageRelease::SOURCE_PROTECTION_NONE,
            $signerCertId, $issuedAt,
        );

        return $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex($signerHolderSeed)));
    }

    protected function packageWithdrawal(
        string $withdrawalId, string $releaseId, string $signerCertId, int $signerHolderSeed,
        string $reasonCode = 'security', int $issuedAt = 1600,
    ): PackageWithdrawal {
        $unsigned = new PackageWithdrawal(
            'dlabsos-production-v1', $withdrawalId, $releaseId, $reasonCode, $issuedAt, $signerCertId,
        );

        return $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex($signerHolderSeed)));
    }

    /** @param  string[]  $availableKinds @param  int[]|null  $allowedTermsDays */
    protected function productDefinition(
        string $productId, string $publisherCertId, int $publisherHolderSeed,
        int $catalogVersion = 1, array $availableKinds = ['lifetime'], ?array $allowedTermsDays = null,
        string $status = ProductDefinition::STATUS_ACTIVE, ?string $termsHash = null, int $publishedAt = 1000,
    ): ProductDefinition {
        $unsigned = new ProductDefinition(
            'dlabsos-production-v1', $productId, 'Produk Uji', 'deskripsi uji',
            $availableKinds, $allowedTermsDays, '0.0.0', null, 'v1', $termsHash ?? str_repeat('te', 32),
            $status, $catalogVersion, $publishedAt, $publisherCertId,
        );

        return $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex($publisherHolderSeed)));
    }

    protected function vendorOffer(
        string $offerId, string $sellerCertId, int $sellerHolderSeed, SignerEndpointBinding $binding,
        string $productId, string $kind = 'lifetime', ?int $termDays = null,
        int $amountMinor = 10000, int $validFrom = 1000, int $validUntil = 999999999,
    ): VendorOffer {
        $unsigned = new VendorOffer(
            'dlabsos-production-v1', $offerId, $this->keypair($sellerHolderSeed)['public_hex'], $sellerCertId,
            $binding->contentHash(), $binding->endpointId, $binding->encryptionPubkey,
            $productId, $kind, $termDays, 'idr', $amountMinor, $validFrom, $validUntil, null,
        );

        return $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex($sellerHolderSeed)));
    }
}
