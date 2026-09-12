<?php

namespace App\Plugins\DMarket\Package\Models;

use App\Plugins\DMarket\Package\PackageRelease;
use Illuminate\Database\Eloquent\Model;

/**
 * Baris = satu `PackageRelease` tervalidasi atau quarantined —
 * content-addressed via `content_hash`. Pola sama `StoredVendorOffer`.
 *
 * `verify_status` (valid|quarantined) adalah status KRIPTOGRAFIS, bukan status
 * bisnis: release yang ditarik TIDAK diubah statusnya di sini, penarikan
 * hidup sebagai baris `StoredPackageWithdrawal` sendiri (append-only).
 */
class StoredPackageRelease extends Model
{
    public const string VERIFY_VALID = 'valid';

    public const string VERIFY_QUARANTINED = 'quarantined';

    protected $table = 'dmarket_package_releases';

    protected $primaryKey = 'content_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'content_hash', 'schema_version', 'network_id', 'release_id', 'product_id',
        'version', 'artifact_hash', 'artifact_size', 'artifact_format', 'platform',
        'min_kernel', 'max_kernel', 'manifest_hash', 'source_protection',
        'release_signer_cert_id', 'issued_at', 'signature', 'verify_status', 'missing_refs',
    ];

    protected function casts(): array
    {
        return ['missing_refs' => 'array'];
    }

    public function toPackageRelease(): PackageRelease
    {
        return new PackageRelease(
            networkId: $this->network_id,
            releaseId: $this->release_id,
            productId: $this->product_id,
            version: $this->version,
            artifactHash: $this->artifact_hash,
            artifactSize: $this->artifact_size,
            artifactFormat: $this->artifact_format,
            platform: $this->platform,
            minKernel: $this->min_kernel,
            maxKernel: $this->max_kernel,
            manifestHash: $this->manifest_hash,
            sourceProtection: $this->source_protection,
            releaseSignerCertId: $this->release_signer_cert_id,
            issuedAt: $this->issued_at,
            signature: $this->signature,
            schemaVersion: $this->schema_version,
        );
    }

    public static function fromPackageRelease(PackageRelease $release, string $verifyStatus, ?array $missingRefs = null): self
    {
        return new self([
            'content_hash' => $release->contentHash(),
            'schema_version' => $release->schemaVersion,
            'network_id' => $release->networkId,
            'release_id' => $release->releaseId,
            'product_id' => $release->productId,
            'version' => $release->version,
            'artifact_hash' => $release->artifactHash,
            'artifact_size' => $release->artifactSize,
            'artifact_format' => $release->artifactFormat,
            'platform' => $release->platform,
            'min_kernel' => $release->minKernel,
            'max_kernel' => $release->maxKernel,
            'manifest_hash' => $release->manifestHash,
            'source_protection' => $release->sourceProtection,
            'release_signer_cert_id' => $release->releaseSignerCertId,
            'issued_at' => $release->issuedAt,
            'signature' => $release->signature,
            'verify_status' => $verifyStatus,
            'missing_refs' => $missingRefs,
        ]);
    }
}
