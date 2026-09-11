<?php

namespace App\Marketplace\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Penjual menerima pesanan dengan **harga final + ongkir final**
 * (52-marketplace/10-fulfillment-and-disputes.md §1).
 *
 * `item_minor` dan `shipping_minor` sengaja DIPISAH, bukan satu total: ongkir adalah
 * hal yang paling sering diperselisihkan di jual-beli barang, dan total gabungan
 * membuat "ongkirnya tidak seperti yang dijanjikan" tak bisa dibuktikan dari objek
 * bertanda tangan mana pun.
 *
 * Harga di listing cuma indikatif; angka DI SINI yang mengikat, karena ongkir &
 * ketersediaan baru pasti di titik ini.
 */
final readonly class ListingOrderAccepted extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $listingContentHash,
        public int $itemMinor,
        public int $shippingMinor,
        public string $currency,
        public int $paymentDeadline,
        public string $paymentInstructions,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_LISTING_ORDER_ACCEPTED;
    }

    public function totalMinor(): int
    {
        return $this->itemMinor + $this->shippingMinor;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'listing_content_hash' => $this->listingContentHash,
            'item_minor' => $this->itemMinor,
            'shipping_minor' => $this->shippingMinor,
            'currency' => $this->currency,
            'payment_deadline' => $this->paymentDeadline,
            'payment_instructions' => $this->paymentInstructions,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->listingContentHash, $this->itemMinor,
            $this->shippingMinor, $this->currency, $this->paymentDeadline, $this->paymentInstructions,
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
            listingContentHash: $data['listing_content_hash'],
            itemMinor: (int) $data['item_minor'],
            shippingMinor: (int) $data['shipping_minor'],
            currency: $data['currency'],
            paymentDeadline: (int) $data['payment_deadline'],
            paymentInstructions: (string) $data['payment_instructions'],
            signature: $data['signature'] ?? '',
            schemaVersion: (int) $data['schema_version'],
        );
    }
}
