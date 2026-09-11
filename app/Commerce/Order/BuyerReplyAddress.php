<?php

namespace App\Commerce\Order;

/**
 * Alamat balasan buyer, embedded field di `OrderRequest` (bukan struct
 * signed berdiri sendiri). Integritasnya sudah tercakup `OrderRequest::signature`
 * (menandatangani SELURUH payload termasuk field ini) — TIDAK punya
 * signature_by_endpoint_key sendiri seperti draft awal 35-order-protocol.md
 * (redundan, dan tak ada jalur PHP memperoleh signature dari private key
 * endpoint P2P — lihat catatan koreksi di dokumen itu).
 */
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
