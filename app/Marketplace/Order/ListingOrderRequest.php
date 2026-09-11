<?php

namespace App\Marketplace\Order;

use App\Commerce\Order\BuyerReplyAddress;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Pesanan barang fisik dari sebuah `Listing`
 * (52-marketplace/10-fulfillment-and-disputes.md §1).
 *
 * **Kenapa bukan `App\Commerce\Order\OrderRequest`.** Objek bersama itu membawa
 * `offer_hash`, `requested_kind`, `requested_term_days`, `accepted_terms_hash`, dan
 * `signer_endpoint_binding_hash` — lima field yang tak satu pun punya arti untuk
 * sapu. Menumpanginya berarti mengisi field dengan kebohongan sopan, dan
 * kebohongan itu ikut ditandatangani.
 *
 * `listing_content_hash` mengunci **persis** objek listing yang dilihat pembeli
 * (termasuk harga saat itu). Kalau penjual menerbitkan versi baru lebih mahal
 * sesudah pesanan dikirim, hash ini yang jadi rujukan sengketa.
 *
 * **Tak ada satu pun field PII di sini.** `shipping_region` sengaja kasar (mis.
 * "jawa-barat"); alamat baru dikirim lewat mailbox SESUDAH `Accepted`, lewat aksi
 * eksplisit pembeli — lihat `ShippingContact`.
 */
final readonly class ListingOrderRequest extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $listingId,
        public string $listingContentHash,
        public string $sellerEndpointId,
        public string $buyerSignerPubkey,
        public int $quantity,
        public string $shippingRegion,
        public BuyerReplyAddress $buyerReplyAddress,
        public ?string $buyerNote,
        public int $createdAt,
        public string $nonce,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_LISTING_ORDER_REQUEST;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'listing_id' => $this->listingId,
            'listing_content_hash' => $this->listingContentHash,
            'seller_endpoint_id' => $this->sellerEndpointId,
            'buyer_signer_pubkey' => $this->buyerSignerPubkey,
            'quantity' => $this->quantity,
            'shipping_region' => $this->shippingRegion,
            'buyer_reply_address' => $this->buyerReplyAddress->toArray(),
            'buyer_note' => $this->buyerNote,
            'created_at' => $this->createdAt,
            'nonce' => $this->nonce,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->listingId, $this->listingContentHash,
            $this->sellerEndpointId, $this->buyerSignerPubkey, $this->quantity, $this->shippingRegion,
            $this->buyerReplyAddress, $this->buyerNote, $this->createdAt, $this->nonce,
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
            listingId: $data['listing_id'],
            listingContentHash: $data['listing_content_hash'],
            sellerEndpointId: $data['seller_endpoint_id'],
            buyerSignerPubkey: $data['buyer_signer_pubkey'],
            quantity: (int) $data['quantity'],
            shippingRegion: $data['shipping_region'],
            buyerReplyAddress: BuyerReplyAddress::fromArray($data['buyer_reply_address']),
            buyerNote: $data['buyer_note'] ?? null,
            createdAt: (int) $data['created_at'],
            nonce: $data['nonce'],
            signature: $data['signature'] ?? '',
            schemaVersion: (int) $data['schema_version'],
        );
    }
}
