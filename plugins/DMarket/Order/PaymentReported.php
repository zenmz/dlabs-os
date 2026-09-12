<?php

namespace App\Plugins\DMarket\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/** Wire object #3 order protocol — buyer melaporkan transfer manual sudah dilakukan. `proof_blob_id` opsional (retensi lokal, tak wajib). */
final readonly class PaymentReported extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $transferReference,
        public int $transferTimeClaimed,
        public int $amountClaimed,
        public ?string $proofBlobId,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_PAYMENT_REPORTED;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'transfer_reference' => $this->transferReference,
            'transfer_time_claimed' => $this->transferTimeClaimed,
            'amount_claimed' => $this->amountClaimed,
            'proof_blob_id' => $this->proofBlobId,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->transferReference, $this->transferTimeClaimed,
            $this->amountClaimed, $this->proofBlobId, $signature, $this->schemaVersion,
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
            transferReference: $data['transfer_reference'],
            transferTimeClaimed: $data['transfer_time_claimed'],
            amountClaimed: $data['amount_claimed'],
            proofBlobId: $data['proof_blob_id'],
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }
}
