<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\BuyerReplyAddress;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Wire object #1 order protocol (35-order-protocol.md) — buyer meminta
 * offer/produk, ditandatangani role KeyVault `buyer` (BUKAN identitas
 * transport P2P — lihat catatan koreksi dokumen). `offer_hash`/
 * `accepted_terms_hash`/`requested_product_id` diisi `OrderService::submit()`
 * dari `VendorOffer`/`ProductDefinition` TERVERIFIKASI (MarketStore, slice 6A)
 * — bukan input buyer mentah lagi.
 */
final readonly class OrderRequest extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $offerHash,
        public string $sellerEndpointId,
        public ?string $signerEndpointBindingHash,
        public string $buyerNodePubkey,
        public string $requestedProductId,
        public string $requestedKind,
        public ?int $requestedTermDays,
        public string $acceptedTermsHash,
        public BuyerReplyAddress $buyerReplyAddress,
        public ?string $buyerNote,
        public int $createdAt,
        public string $nonce,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_ORDER_REQUEST;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'offer_hash' => $this->offerHash,
            'seller_endpoint_id' => $this->sellerEndpointId,
            'signer_endpoint_binding_hash' => $this->signerEndpointBindingHash,
            'buyer_node_pubkey' => $this->buyerNodePubkey,
            'requested_product_id' => $this->requestedProductId,
            'requested_kind' => $this->requestedKind,
            'requested_term_days' => $this->requestedTermDays,
            'accepted_terms_hash' => $this->acceptedTermsHash,
            'buyer_reply_address' => $this->buyerReplyAddress->toArray(),
            'buyer_note' => $this->buyerNote,
            'created_at' => $this->createdAt,
            'nonce' => $this->nonce,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->offerHash, $this->sellerEndpointId,
            $this->signerEndpointBindingHash, $this->buyerNodePubkey, $this->requestedProductId,
            $this->requestedKind, $this->requestedTermDays, $this->acceptedTermsHash,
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
            offerHash: $data['offer_hash'],
            sellerEndpointId: $data['seller_endpoint_id'],
            signerEndpointBindingHash: $data['signer_endpoint_binding_hash'],
            buyerNodePubkey: $data['buyer_node_pubkey'],
            requestedProductId: $data['requested_product_id'],
            requestedKind: $data['requested_kind'],
            requestedTermDays: $data['requested_term_days'],
            acceptedTermsHash: $data['accepted_terms_hash'],
            buyerReplyAddress: BuyerReplyAddress::fromArray($data['buyer_reply_address']),
            buyerNote: $data['buyer_note'],
            createdAt: $data['created_at'],
            nonce: $data['nonce'],
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }
}
