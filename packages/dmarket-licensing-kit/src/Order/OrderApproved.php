<?php

namespace DLabs\DMarketLicensingKit\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/** Wire object #4 order protocol — seller menyatakan order disetujui + link ke IssuerEvent yang sudah diterbitkan. LicenseBundle dikirim TERPISAH (pesan berikutnya, reuse LicenseBundleMailboxSender Fase 4). */
final readonly class OrderApproved extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $approvalId,
        public string $licenseId,
        public string $licenseEventHash,
        public int $approvedAt,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_ORDER_APPROVED;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'approval_id' => $this->approvalId,
            'license_id' => $this->licenseId,
            'license_event_hash' => $this->licenseEventHash,
            'approved_at' => $this->approvedAt,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->approvalId, $this->licenseId,
            $this->licenseEventHash, $this->approvedAt, $signature, $this->schemaVersion,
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
            orderId: $data['order_id'],
            approvalId: $data['approval_id'],
            licenseId: $data['license_id'],
            licenseEventHash: $data['license_event_hash'],
            approvedAt: $data['approved_at'],
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }
}
