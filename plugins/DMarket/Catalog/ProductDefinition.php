<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Katalog produk authoritative (32-market-catalog-and-discovery.md) —
 * diterbitkan operational admin signer (capability `catalog.publish`),
 * TIDAK PERNAH reseller (reseller cuma jual offer di atas produk yang
 * sudah ada). Content-addressed via `contentHash()`; retire/perubahan
 * apa pun WAJIB objek signed baru dengan `catalog_version` naik, bukan
 * update in-place (lihat MarketStore — produk lama tetap dapat diverifikasi
 * demi lisensi lifetime yang sudah terbit).
 */
final readonly class ProductDefinition extends SignedStruct
{
    public const string STATUS_ACTIVE = 'active';

    public const string STATUS_RETIRED = 'retired';

    /**
     * @param  string[]  $availableKinds  nilai App\Licensing\License\LicensePayload::KIND_*
     * @param  int[]|null  $allowedTermsDays  wajib terisi kalau availableKinds memuat "subscription"; null berarti produk lifetime-only
     */
    public function __construct(
        public string $networkId,
        public string $productId,
        public string $displayName,
        public string $description,
        public array $availableKinds,
        public ?array $allowedTermsDays,
        public string $minKernel,
        public ?string $maxKernel,
        public string $termsVersion,
        public string $termsHash,
        public string $status,
        public int $catalogVersion,
        public int $publishedAt,
        public string $publisherCertId,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_PRODUCT_DEFINITION;
    }

    /** @return array<string, mixed> field yang di-hash/ditandatangani (TANPA signature). */
    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'product_id' => $this->productId,
            'display_name' => $this->displayName,
            'description' => $this->description,
            'available_kinds' => array_values($this->availableKinds),
            'allowed_terms_days' => $this->allowedTermsDays !== null ? array_values($this->allowedTermsDays) : null,
            'compatibility' => ['min_kernel' => $this->minKernel, 'max_kernel' => $this->maxKernel],
            'terms_version' => $this->termsVersion,
            'terms_hash' => $this->termsHash,
            'status' => $this->status,
            'catalog_version' => $this->catalogVersion,
            'published_at' => $this->publishedAt,
            'publisher_cert_id' => $this->publisherCertId,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->productId, $this->displayName, $this->description,
            $this->availableKinds, $this->allowedTermsDays, $this->minKernel, $this->maxKernel,
            $this->termsVersion, $this->termsHash, $this->status, $this->catalogVersion,
            $this->publishedAt, $this->publisherCertId, $signature, $this->schemaVersion,
        );
    }

    public function toArray(): array
    {
        return [...$this->payload(), 'signature' => $this->signature];
    }

    public static function fromArray(array $data): self
    {
        $compatibility = $data['compatibility'] ?? [];

        return new self(
            networkId: $data['network_id'],
            productId: $data['product_id'],
            displayName: $data['display_name'],
            description: $data['description'],
            availableKinds: $data['available_kinds'],
            allowedTermsDays: $data['allowed_terms_days'],
            minKernel: $compatibility['min_kernel'],
            maxKernel: $compatibility['max_kernel'],
            termsVersion: $data['terms_version'],
            termsHash: $data['terms_hash'],
            status: $data['status'],
            catalogVersion: $data['catalog_version'],
            publishedAt: $data['published_at'],
            publisherCertId: $data['publisher_cert_id'],
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }

    public function isActive(): bool
    {
        return $this->status === self::STATUS_ACTIVE;
    }

    public function allowsKind(string $kind): bool
    {
        return in_array($kind, $this->availableKinds, true);
    }

    /** null berarti lifetime (tanpa term); allowed_terms_days null berarti produk tak menjual subscription sama sekali. */
    public function allowsTermDays(?int $termDays): bool
    {
        if ($termDays === null) {
            return true;
        }

        return $this->allowedTermsDays !== null && in_array($termDays, $this->allowedTermsDays, true);
    }
}
