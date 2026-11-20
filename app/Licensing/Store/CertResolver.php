<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ReleaseSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use InvalidArgumentException;

/** Resolves certs from the stored governance forest; `ReleaseSignerCert` is never returned by `resolve()` (key separation). */
final class CertResolver
{
    public const string TYPE_OPERATIONAL_SIGNER = 'operational-signer';

    public const string TYPE_RESELLER = 'reseller';

    public const string TYPE_RELEASE_SIGNER = 'release-signer';

    public function resolve(string $certId): OperationalSignerCert|ResellerCert|null
    {
        $cert = $this->resolveAny($certId);

        // Fail-closed: a release signer is never valid on the license/catalog path.
        return $cert instanceof ReleaseSignerCert ? null : $cert;
    }

    public function resolveReleaseSigner(string $certId): ?ReleaseSignerCert
    {
        $cert = $this->resolveAny($certId);

        return $cert instanceof ReleaseSignerCert ? $cert : null;
    }

    private function resolveAny(string $certId): OperationalSignerCert|ResellerCert|ReleaseSignerCert|null
    {
        $row = StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_ISSUE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->first(fn (StoredAuthorityEvent $r) => ($r->payload['cert']['cert_id'] ?? null) === $certId);

        if ($row === null) {
            return null;
        }

        return self::buildFromPayload($row->payload['cert_type'] ?? null, $row->payload['cert'] ?? null);
    }

    /** Whether a per-cert_id `cert-revoke` AuthorityEvent exists; `cascade-revoke` is deliberately not counted. */
    public function isRevoked(string $certId): bool
    {
        return in_array($certId, $this->revokedCertIds(), true);
    }

    /**
     * Set form of `isRevoked()` for read paths filtering many rows; deliberately uncached because Octane containers outlive requests.
     *
     * @return string[]
     */
    public function revokedCertIds(): array
    {
        return StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_REVOKE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->map(fn (StoredAuthorityEvent $r) => $r->payload['cert_id'] ?? null)
            ->filter(fn (?string $certId) => $certId !== null)
            ->unique()
            ->values()
            ->all();
    }

    public function holderPubkey(OperationalSignerCert|ResellerCert|ReleaseSignerCert $cert): string
    {
        return $cert instanceof ResellerCert ? $cert->resellerPubkey : $cert->holderPubkey;
    }

    /** Inverse of `buildFromPayload()`: the `cert_type` discriminator for a cert instance. */
    public static function certType(OperationalSignerCert|ResellerCert|ReleaseSignerCert $cert): string
    {
        return match (true) {
            $cert instanceof ResellerCert => self::TYPE_RESELLER,
            $cert instanceof ReleaseSignerCert => self::TYPE_RELEASE_SIGNER,
            default => self::TYPE_OPERATIONAL_SIGNER,
        };
    }

    /** Rebuilds a cert from a `{cert_type, cert:{...}}` payload; reused by `License\LicenseBundle::fromArray()`. */
    public static function buildFromPayload(?string $certType, ?array $c): OperationalSignerCert|ResellerCert|ReleaseSignerCert|null
    {
        if ($certType === null || $c === null) {
            return null;
        }

        try {
            return self::instantiate($certType, $c);
        } catch (InvalidArgumentException) {
            // A malformed payload on the read path becomes an unknown cert (fail-closed) instead of throwing.
            return null;
        }
    }

    private static function instantiate(string $certType, array $c): OperationalSignerCert|ResellerCert|ReleaseSignerCert|null
    {
        return match ($certType) {
            self::TYPE_OPERATIONAL_SIGNER => new OperationalSignerCert(
                networkId: $c['network_id'],
                certId: $c['cert_id'],
                holderPubkey: $c['holder_pubkey'],
                capabilities: $c['capabilities'],
                productScope: $c['product_scope'],
                quota: $c['quota'],
                notBefore: $c['not_before'],
                notAfter: $c['not_after'],
                rootEpoch: $c['root_epoch'],
                rootSignatures: $c['root_signatures'],
                schemaVersion: $c['schema_version'],
            ),
            self::TYPE_RESELLER => new ResellerCert(
                networkId: $c['network_id'],
                certId: $c['cert_id'],
                resellerPubkey: $c['reseller_pubkey'],
                displayNameHash: $c['display_name_hash'],
                productScope: $c['product_scope'],
                allowedKinds: $c['allowed_kinds'],
                maxSubscriptionDays: $c['max_subscription_days'],
                baseQuota: $c['base_quota'],
                resellerAgreementHash: $c['reseller_agreement_hash'],
                notBefore: $c['not_before'],
                notAfter: $c['not_after'],
                rootEpoch: $c['root_epoch'],
                rootSignatures: $c['root_signatures'],
                schemaVersion: $c['schema_version'],
            ),
            self::TYPE_RELEASE_SIGNER => new ReleaseSignerCert(
                networkId: $c['network_id'],
                certId: $c['cert_id'],
                holderPubkey: $c['holder_pubkey'],
                productScope: $c['product_scope'],
                notBefore: $c['not_before'],
                notAfter: $c['not_after'],
                rootEpoch: $c['root_epoch'],
                rootSignatures: $c['root_signatures'],
                schemaVersion: $c['schema_version'],
            ),
            default => null,
        };
    }
}
