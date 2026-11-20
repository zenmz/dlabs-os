<?php

namespace App\Commerce\Order;

/** Embedded in `OrderRequest`; integrity is covered by `OrderRequest::signature`, so it has no signature of its own. */
final readonly class BuyerReplyAddress
{
    public function __construct(
        public string $endpointId,
        public string $encryptionPubkey,
        public int $validUntil,
    ) {}

    public function toArray(): array
    {
        return [
            'endpoint_id' => $this->endpointId,
            'encryption_pubkey' => $this->encryptionPubkey,
            'valid_until' => $this->validUntil,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            endpointId: $data['endpoint_id'],
            encryptionPubkey: $data['encryption_pubkey'],
            validUntil: $data['valid_until'],
        );
    }
}
