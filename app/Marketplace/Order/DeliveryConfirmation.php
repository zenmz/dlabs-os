<?php

namespace App\Marketplace\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Pembeli menyatakan barang diterima.
 *
 * Objek ini **hanya boleh** lahir dari pembeli — penjual DILARANG menyatakan
 * barangnya sudah diterima (52-marketplace/10-fulfillment-and-disputes.md §1).
 * Aturan itu ditegakkan `MarketplaceOrderService::confirmReceived()` yang menuntut
 * record `role=buyer`; di sini ia dicatat supaya pembacanya tak salah paham bahwa
 * "signature valid" berarti "pengirimnya berhak".
 */
final readonly class DeliveryConfirmation extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public int $receivedAt,
        public ?string $buyerNote = null,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_DELIVERY_CONFIRMATION;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'received_at' => $this->receivedAt,
            'buyer_note' => $this->buyerNote,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->receivedAt, $this->buyerNote,
            $signature, $this->schemaVersion,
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
            receivedAt: (int) $data['received_at'],
            buyerNote: $data['buyer_note'] ?? null,
            signature: $data['signature'] ?? '',
            schemaVersion: (int) $data['schema_version'],
        );
    }
}
