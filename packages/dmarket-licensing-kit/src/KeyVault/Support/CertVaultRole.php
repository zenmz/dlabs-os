<?php

namespace DLabs\DMarketLicensingKit\KeyVault\Support;

use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use InvalidArgumentException;

/**
 * Pemetaan cert_type -> lokasi & role envelope key pemegangnya.
 *
 * Ada supaya string `"operational-signer/{$certId}"` berhenti ditulis ulang di
 * tiap controller. Bukan kerapian belaka: `DMarketOpsController::destroy()`
 * dulu meng-hardcode path operational-signer, sehingga begitu antreannya
 * menampung 3 tipe, membatalkan request reseller akan menghapus envelope cert
 * operational bernama sama dan meninggalkan envelope reseller yatim.
 *
 * Perhatikan direktori vault reseller & release-signer kebetulan senama dengan
 * cert_type-nya, tapi operational-signer TIDAK: role envelope-nya bernama
 * `operational-admin`. Dua sumbu berbeda, jangan disamakan.
 */
final class CertVaultRole
{
    /** Path relatif di bawah storage/licensing/keys/ — dipakai `KeyVaultPaths::envelope()`/`attempts()`. */
    public static function path(string $certType, string $certId): string
    {
        return self::dir($certType)."/{$certId}";
    }

    /** Direktori vault untuk tipe ini, tanpa cert_id. */
    public static function dir(string $certType): string
    {
        return match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => 'operational-signer',
            CertResolver::TYPE_RESELLER => 'reseller',
            CertResolver::TYPE_RELEASE_SIGNER => 'release-signer',
            default => throw new InvalidArgumentException("cert_type \"{$certType}\" tidak dikenal."),
        };
    }

    /** Role envelope (`KeyEnvelope::ROLE_*`) yang mengunci key pemegang cert tipe ini. */
    public static function envelopeRole(string $certType): string
    {
        return match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => KeyEnvelope::ROLE_OPERATIONAL_ADMIN,
            CertResolver::TYPE_RESELLER => KeyEnvelope::ROLE_RESELLER,
            CertResolver::TYPE_RELEASE_SIGNER => KeyEnvelope::ROLE_RELEASE_SIGNER,
            default => throw new InvalidArgumentException("cert_type \"{$certType}\" tidak dikenal."),
        };
    }
}
