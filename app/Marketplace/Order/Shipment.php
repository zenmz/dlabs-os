<?php

namespace App\Marketplace\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Penjual menyatakan barang dikirim.
 *
 * **Resi opsional** (menjawab pertanyaan terbuka §6
 * 52-marketplace/10-fulfillment-and-disputes.md): mewajibkan nomor resi akan
 * mengecualikan antar-sendiri dan COD — justru transaksi lingkaran-kenal yang paling
 * cocok untuk marketplace ini.
 *
 * `contact_hash` = komitmen atas alamat yang dipakai penjual, BUKAN alamatnya.
 * Dengan begitu sengketa "dikirim ke alamat yang salah" bisa dibuktikan tanpa
 * menyebarkan alamat siapa pun. Nomor resi sendiri adalah PII lunak (bisa dipakai
 * melacak), jadi objek ini TIDAK PERNAH masuk feed/broadcast — hanya mailbox 1:1.
 */
final readonly class Shipment extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $contactHash,
        public int $shippedAt,
        public ?string $carrier = null,
        public ?string $trackingRef = null,
        public ?int $etaAt = null,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_SHIPMENT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'contact_hash' => $this->contactHash,
            'shipped_at' => $this->shippedAt,
            'carrier' => $this->carrier,
            'tracking_ref' => $this->trackingRef,
            'eta_at' => $this->etaAt,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->contactHash, $this->shippedAt,
            $this->carrier, $this->trackingRef, $this->etaAt, $signature, $this->schemaVersion,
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
            contactHash: $data['contact_hash'],
            shippedAt: (int) $data['shipped_at'],
            carrier: $data['carrier'] ?? null,
            trackingRef: $data['tracking_ref'] ?? null,
            etaAt: isset($data['eta_at']) ? (int) $data['eta_at'] : null,
            signature: $data['signature'] ?? '',
            schemaVersion: (int) $data['schema_version'],
        );
    }
}
