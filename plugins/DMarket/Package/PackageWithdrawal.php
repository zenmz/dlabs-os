<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Penarikan release (mis. ditemukan bug kritis/keamanan) — event baru,
 * TIDAK menghapus PackageRelease lama (append-only, sama seperti event
 * lisensi). 40-package-delivery.md.
 */
final readonly class PackageWithdrawal extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $withdrawalId,
        public string $releaseId,
        public string $reasonCode,
        public int $issuedAt,
        public string $releaseSignerCertId,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_PACKAGE_WITHDRAWAL;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'withdrawal_id' => $this->withdrawalId,
            'release_id' => $this->releaseId,
            'reason_code' => $this->reasonCode,
            'issued_at' => $this->issuedAt,
            'release_signer_cert_id' => $this->releaseSignerCertId,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->withdrawalId, $this->releaseId, $this->reasonCode,
            $this->issuedAt, $this->releaseSignerCertId, $signature, $this->schemaVersion,
        );
    }

    public function toArray(): array
    {
        return [...$this->payload(), 'signature' => $this->signature];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            networkId: $data['network_id'],
            withdrawalId: $data['withdrawal_id'],
            releaseId: $data['release_id'],
            reasonCode: $data['reason_code'],
            issuedAt: $data['issued_at'],
            releaseSignerCertId: $data['release_signer_cert_id'],
            signature: $data['signature'] ?? '',
            schemaVersion: $data['schema_version'],
        );
    }
}
