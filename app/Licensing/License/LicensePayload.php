<?php

namespace App\Licensing\License;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use InvalidArgumentException;

/**
 * Payload PRIVAT lisensi (issue/renew/migrate/revoke) — hanya beredar ke
 * pihak berkepentingan lewat LicenseBundle, TIDAK pernah dikirim mentah
 * lewat feed() publik. `license_commitment` = sha256(LICENSE_PAYLOAD_TAG ||
 * canonical(payload)) mengikat event publik tanpa membocorkan isi.
 * 20-license-chain.md.
 */
final readonly class LicensePayload
{
    public const string TYPE_ISSUE = 'issue';

    public const string TYPE_RENEW = 'renew';

    public const string TYPE_MIGRATE = 'migrate';

    public const string TYPE_REVOKE = 'revoke';

    public const string KIND_LIFETIME = 'lifetime';

    public const string KIND_SUBSCRIPTION = 'subscription';

    public function __construct(
        public string $networkId,
        public string $payloadType,
        public string $commitmentSalt,
        public string $licenseId,
        public string $productId,
        public string $kind,
        public ?string $nodePubkey,
        public int $issuedAt,
        public ?int $effectiveExpiry,
        public string $termsHash,
        public ?string $replacesCommitment,
        public ?string $orderRefHash,
        public ?string $reasonCode,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {
        if (! in_array($payloadType, [self::TYPE_ISSUE, self::TYPE_RENEW, self::TYPE_MIGRATE, self::TYPE_REVOKE], true)) {
            throw new InvalidArgumentException("LicensePayload payload_type tak dikenal: {$payloadType}");
        }

        if (! in_array($kind, [self::KIND_LIFETIME, self::KIND_SUBSCRIPTION], true)) {
            throw new InvalidArgumentException("LicensePayload kind tak dikenal: {$kind}");
        }
    }

    public function toArray(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'payload_type' => $this->payloadType,
            'commitment_salt' => $this->commitmentSalt,
            'license_id' => $this->licenseId,
            'product_id' => $this->productId,
            'kind' => $this->kind,
            'node_pubkey' => $this->nodePubkey,
            'issued_at' => $this->issuedAt,
            'effective_expiry' => $this->effectiveExpiry,
            'terms_hash' => $this->termsHash,
            'replaces_commitment' => $this->replacesCommitment,
            'order_ref_hash' => $this->orderRefHash,
            'reason_code' => $this->reasonCode,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            networkId: $data['network_id'],
            payloadType: $data['payload_type'],
            commitmentSalt: $data['commitment_salt'],
            licenseId: $data['license_id'],
            productId: $data['product_id'],
            kind: $data['kind'],
            nodePubkey: $data['node_pubkey'] ?? null,
            issuedAt: $data['issued_at'],
            effectiveExpiry: $data['effective_expiry'] ?? null,
            termsHash: $data['terms_hash'],
            replacesCommitment: $data['replaces_commitment'] ?? null,
            orderRefHash: $data['order_ref_hash'] ?? null,
            reasonCode: $data['reason_code'] ?? null,
            schemaVersion: $data['schema_version'] ?? DomainSeparation::SCHEMA_VERSION,
        );
    }

    /** license_commitment = sha256(LICENSE_PAYLOAD_TAG || canonical(payload)). */
    public function commitment(): string
    {
        return Canonical::sha256Hex(DomainSeparation::LICENSE_PAYLOAD_TAG.Canonical::encode($this->toArray()));
    }
}
