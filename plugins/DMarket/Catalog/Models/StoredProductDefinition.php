<?php

namespace App\Plugins\DMarket\Catalog\Models;

use App\Plugins\DMarket\Catalog\ProductDefinition;
use Illuminate\Database\Eloquent\Model;

/**
 * Baris = satu `ProductDefinition` (App\Plugins\DMarket\Catalog\ProductDefinition)
 * tervalidasi atau quarantined — content-addressed via `content_hash`
 * (`contentHash()`), append-only per `catalog_version` (paralel StoredIssuerEvent).
 *
 * CATATAN: kolom `status` = business status SIGNED (active|retired, bagian
 * payload ProductDefinition), TERPISAH dari `verify_status` = status
 * verifikasi lokal (valid|quarantined, sama makna STATUS_VALID/QUARANTINED
 * StoredAuthorityEvent) — jangan disatukan, dua sumbu berbeda.
 */
class StoredProductDefinition extends Model
{
    public const string VERIFY_VALID = 'valid';

    public const string VERIFY_QUARANTINED = 'quarantined';

    protected $table = 'dmarket_catalog_products';

    protected $primaryKey = 'content_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'content_hash', 'schema_version', 'network_id', 'product_id',
        'display_name', 'description', 'available_kinds', 'allowed_terms_days',
        'min_kernel', 'max_kernel', 'terms_version', 'terms_hash', 'status',
        'catalog_version', 'published_at', 'publisher_cert_id', 'signature',
        'verify_status', 'missing_refs',
    ];

    protected function casts(): array
    {
        return [
            'available_kinds' => 'array',
            'allowed_terms_days' => 'array',
            'missing_refs' => 'array',
        ];
    }

    public function toProductDefinition(): ProductDefinition
    {
        return new ProductDefinition(
            networkId: $this->network_id,
            productId: $this->product_id,
            displayName: $this->display_name,
            description: $this->description,
            availableKinds: $this->available_kinds ?? [],
            allowedTermsDays: $this->allowed_terms_days,
            minKernel: $this->min_kernel,
            maxKernel: $this->max_kernel,
            termsVersion: $this->terms_version,
            termsHash: $this->terms_hash,
            status: $this->status,
            catalogVersion: $this->catalog_version,
            publishedAt: $this->published_at,
            publisherCertId: $this->publisher_cert_id,
            signature: $this->signature,
            schemaVersion: $this->schema_version,
        );
    }

    public static function fromProductDefinition(ProductDefinition $product, string $verifyStatus, ?array $missingRefs = null): self
    {
        return new self([
            'content_hash' => $product->contentHash(),
            'schema_version' => $product->schemaVersion,
            'network_id' => $product->networkId,
            'product_id' => $product->productId,
            'display_name' => $product->displayName,
            'description' => $product->description,
            'available_kinds' => $product->availableKinds,
            'allowed_terms_days' => $product->allowedTermsDays,
            'min_kernel' => $product->minKernel,
            'max_kernel' => $product->maxKernel,
            'terms_version' => $product->termsVersion,
            'terms_hash' => $product->termsHash,
            'status' => $product->status,
            'catalog_version' => $product->catalogVersion,
            'published_at' => $product->publishedAt,
            'publisher_cert_id' => $product->publisherCertId,
            'signature' => $product->signature,
            'verify_status' => $verifyStatus,
            'missing_refs' => $missingRefs,
        ]);
    }
}
