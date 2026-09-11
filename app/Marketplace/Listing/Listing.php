<?php

namespace App\Marketplace\Listing;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Satu barang yang dijual peer (52-marketplace/00-listing-and-seller.md).
 *
 * **Self-signed, tanpa rantai cert** — inilah bedanya dari `VendorOffer` vertikal
 * lisensi yang wajib berantai ke root DLabs. Verifikasi listing hanya membuktikan
 * "peer pemegang `seller_signer_pubkey` benar menerbitkan ini", BUKAN bahwa isinya
 * benar, barangnya ada, atau penjualnya jujur (02-ecosystem-concept.md §2).
 *
 * `seller_endpoint_id` adalah KLAIM, bukan fakta yang dibuktikan kriptografis:
 * private key iroh cuma hidup di daemon Rust dan threat-model melarang API
 * arbitrary-sign, jadi tak ada signature endpoint yang bisa dibuat di sini.
 * Kepemilikan endpoint terbukti OPERASIONAL — endpoint palsu berarti order tak
 * pernah sampai ke siapa pun. Presedennya sama dengan `SignerEndpointBinding`
 * dan `BuyerReplyAddress`.
 *
 * Append-only: ubah harga/stok = objek baru dengan `listing_version` lebih tinggi;
 * berhenti berjualan = `status: retired` yang ditandatangani. Tak ada delete.
 */
final readonly class Listing extends SignedStruct
{
    public const string STATUS_ACTIVE = 'active';

    public const string STATUS_RETIRED = 'retired';

    public const string STOCK_AVAILABLE = 'available';

    public const string STOCK_LIMITED = 'limited';

    public const string STOCK_OUT = 'out';

    /**
     * @param  string[]  $shippingRegions
     * @param  array<int, array{blob_sha256: string, size: int, mime: string}>  $media
     */
    public function __construct(
        public string $networkId,
        public string $listingId,
        public string $sellerSignerPubkey,
        public string $sellerEndpointId,
        public string $sellerEncryptionPubkey,
        public string $title,
        public string $description,
        public string $category,
        public string $currency,
        public int $amountMinor,
        public array $shippingRegions,
        public ?string $shippingNote,
        public array $media,
        public string $stockHint,
        public string $status,
        public int $listingVersion,
        public int $publishedAt,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_LISTING;
    }

    /** @return array<string, mixed> field yang di-hash/ditandatangani (TANPA signature). */
    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'listing_id' => $this->listingId,
            'seller_signer_pubkey' => $this->sellerSignerPubkey,
            'seller_endpoint_id' => $this->sellerEndpointId,
            'seller_encryption_pubkey' => $this->sellerEncryptionPubkey,
            'title' => $this->title,
            'description' => $this->description,
            'category' => $this->category,
            'currency' => $this->currency,
            'amount_minor' => $this->amountMinor,
            'shipping_regions' => $this->shippingRegions,
            'shipping_note' => $this->shippingNote,
            'media' => $this->media,
            'stock_hint' => $this->stockHint,
            'status' => $this->status,
            'listing_version' => $this->listingVersion,
            'published_at' => $this->publishedAt,
        ];
    }

    public function isActive(): bool
    {
        return $this->status === self::STATUS_ACTIVE;
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->listingId, $this->sellerSignerPubkey, $this->sellerEndpointId,
            $this->sellerEncryptionPubkey, $this->title, $this->description, $this->category,
            $this->currency, $this->amountMinor, $this->shippingRegions, $this->shippingNote,
            $this->media, $this->stockHint, $this->status, $this->listingVersion,
            $this->publishedAt, $signature, $this->schemaVersion,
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
            listingId: $data['listing_id'],
            sellerSignerPubkey: $data['seller_signer_pubkey'],
            sellerEndpointId: $data['seller_endpoint_id'],
            sellerEncryptionPubkey: $data['seller_encryption_pubkey'],
            title: $data['title'],
            description: $data['description'],
            category: $data['category'],
            currency: $data['currency'],
            amountMinor: $data['amount_minor'],
            shippingRegions: $data['shipping_regions'],
            shippingNote: $data['shipping_note'],
            media: $data['media'],
            stockHint: $data['stock_hint'],
            status: $data['status'],
            listingVersion: $data['listing_version'],
            publishedAt: $data['published_at'],
            signature: $data['signature'] ?? '',
            schemaVersion: $data['schema_version'],
        );
    }
}
