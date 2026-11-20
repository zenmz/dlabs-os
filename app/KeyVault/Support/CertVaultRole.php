<?php

namespace App\KeyVault\Support;

use App\KeyVault\KeyEnvelope;
use App\Licensing\Store\CertResolver;
use InvalidArgumentException;

/** Maps cert_type to the vault location and envelope role of its key holder (operational-signer dir uses role `operational-admin`). */
final class CertVaultRole
{
    /** Path relative to storage/licensing/keys/, as used by `KeyVaultPaths::envelope()`/`attempts()`. */
    public static function path(string $certType, string $certId): string
    {
        return self::dir($certType)."/{$certId}";
    }

    /** Vault directory for this type, without cert_id. */
    public static function dir(string $certType): string
    {
        return match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => 'operational-signer',
            CertResolver::TYPE_RESELLER => 'reseller',
            CertResolver::TYPE_RELEASE_SIGNER => 'release-signer',
            default => throw new InvalidArgumentException("cert_type \"{$certType}\" is unknown."),
        };
    }

    /** Envelope role (`KeyEnvelope::ROLE_*`) that locks the key of this cert type's holder. */
    public static function envelopeRole(string $certType): string
    {
        return match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => KeyEnvelope::ROLE_OPERATIONAL_ADMIN,
            CertResolver::TYPE_RESELLER => KeyEnvelope::ROLE_RESELLER,
            CertResolver::TYPE_RELEASE_SIGNER => KeyEnvelope::ROLE_RELEASE_SIGNER,
            default => throw new InvalidArgumentException("cert_type \"{$certType}\" is unknown."),
        };
    }
}
