<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Penawaran jual atas satu `ProductDefinition` (32-market-catalog-and-discovery.md)
 * — diterbitkan operational admin ATAU reseller (verifier generik, lihat
 * CatalogVerifier::verifyOffer). `offer_hash` dipakai order protocol adalah
 * `contentHash()`, BUKAN field tersendiri. Harga BUKAN bagian LicenseCert —
 * cuma offer_hash yang masuk OrderRequest sebagai bukti apa yang dipilih buyer.
 * Payment instruction (rekening/QR) sengaja TIDAK di sini — itu privat, lewat
 * `OrderAccepted` (lihat Order/OrderAccepted.php).
 */
final readonly class VendorOffer extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $offerId,
        public string $sellerSignerPubkey,
        public string $sellerCertId,
        public string $signerEndpointBindingHash,
        public string $sellerEndpointId,
        public string $sellerEncryptionPubkey,
        public string $productId,
        public string $kind,
        public ?int $termDays,
        public string $currency,
        public int $amountMinor,
        public int $validFrom,
        public int $validUntil,
        public ?string $note,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_VENDOR_OFFER;
    }

    /** @return array<string, mixed> field yang di-hash/ditandatangani (TANPA signature). */
    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'offer_id' => $this->offerId,
            'seller_signer_pubkey' => $this->sellerSignerPubkey,
            'seller_cert_id' => $this->sellerCertId,
            'signer_endpoint_binding_hash' => $this->signerEndpointBindingHash,
            'seller_endpoint_id' => $this->sellerEndpointId,
            'seller_encryption_pubkey' => $this->sellerEncryptionPubkey,
            'product_id' => $this->productId,
            'kind' => $this->kind,
            'term_days' => $this->termDays,
            'currency' => $this->currency,
            'amount_minor' => $this->amountMinor,
            'valid_from' => $this->validFrom,
            'valid_until' => $this->validUntil,
            'note' => $this->note,
        ];
    }

    /** offer_hash dipakai `OrderRequest::offerHash` — alias baca lebih jelas dari `contentHash()`. */
    public function offerHash(): string
    {
        return $this->contentHash();
    }

    public function isValidAt(int $timestamp): bool
    {
        return $timestamp >= $this->validFrom && $timestamp <= $this->validUntil;
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->offerId, $this->sellerSignerPubkey, $this->sellerCertId,
            $this->signerEndpointBindingHash, $this->sellerEndpointId, $this->sellerEncryptionPubkey,
            $this->productId, $this->kind, $this->termDays, $this->currency, $this->amountMinor,
            $this->validFrom, $this->validUntil, $this->note, $signature, $this->schemaVersion,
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
            offerId: $data['offer_id'],
            sellerSignerPubkey: $data['seller_signer_pubkey'],
            sellerCertId: $data['seller_cert_id'],
            signerEndpointBindingHash: $data['signer_endpoint_binding_hash'],
            sellerEndpointId: $data['seller_endpoint_id'],
            sellerEncryptionPubkey: $data['seller_encryption_pubkey'],
            productId: $data['product_id'],
            kind: $data['kind'],
            termDays: $data['term_days'],
            currency: $data['currency'],
            amountMinor: $data['amount_minor'],
            validFrom: $data['valid_from'],
            validUntil: $data['valid_until'],
            note: $data['note'],
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }
}
