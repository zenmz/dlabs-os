<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;

/**
 * Query facade returning only verified releases from non-revoked certs; withdrawn releases still appear in
 * `verifiedRelease*()`, so install callers must use `installableReleases()` or check `isWithdrawn()`.
 * Withdrawals are not filtered by revoked cert (see `PackageIngestPipeline::purgeRevokedCert()`).
 */
final class PackageStore
{
    public function __construct(
        private readonly PackageIngestPipeline $pipeline,
        private readonly CertResolver $certResolver,
    ) {}

    public function verifiedReleaseById(string $releaseId): ?PackageRelease
    {
        $row = StoredPackageRelease::query()
            ->where('release_id', $releaseId)
            ->where('verify_status', StoredPackageRelease::VERIFY_VALID)
            ->whereNotIn('release_signer_cert_id', $this->certResolver->revokedCertIds())
            ->first();

        return $row?->toPackageRelease();
    }

    public function verifiedReleaseByArtifactHash(string $artifactHash): ?PackageRelease
    {
        $row = StoredPackageRelease::query()
            ->where('artifact_hash', $artifactHash)
            ->where('verify_status', StoredPackageRelease::VERIFY_VALID)
            ->whereNotIn('release_signer_cert_id', $this->certResolver->revokedCertIds())
            ->first();

        return $row?->toPackageRelease();
    }

    /** @return PackageRelease[] all verified releases of one product, newest first. */
    public function releasesForProduct(string $productId): array
    {
        return StoredPackageRelease::query()
            ->where('product_id', $productId)
            ->where('verify_status', StoredPackageRelease::VERIFY_VALID)
            ->whereNotIn('release_signer_cert_id', $this->certResolver->revokedCertIds())
            ->orderByDesc('issued_at')
            ->get()
            ->map(fn (StoredPackageRelease $row) => $row->toPackageRelease())
            ->all();
    }

    /**
     * Verified, not withdrawn, platform-compatible.
     *
     * @return PackageRelease[]
     */
    public function installableReleases(string $productId, string $platform): array
    {
        $withdrawn = $this->withdrawnReleaseIds();

        return array_values(array_filter(
            $this->releasesForProduct($productId),
            fn (PackageRelease $r) => ! in_array($r->releaseId, $withdrawn, true) && $r->runsOn($platform),
        ));
    }

    /** @return PackageRelease[] all verified releases (used by the mirror path). */
    public function allVerifiedReleases(): array
    {
        return StoredPackageRelease::query()
            ->where('verify_status', StoredPackageRelease::VERIFY_VALID)
            ->whereNotIn('release_signer_cert_id', $this->certResolver->revokedCertIds())
            ->orderByDesc('issued_at')
            ->get()
            ->map(fn (StoredPackageRelease $row) => $row->toPackageRelease())
            ->all();
    }

    public function isWithdrawn(string $releaseId): bool
    {
        return StoredPackageWithdrawal::query()
            ->where('release_id', $releaseId)
            ->where('verify_status', StoredPackageWithdrawal::VERIFY_VALID)
            ->exists();
    }

    /** @return string[] */
    public function withdrawnReleaseIds(): array
    {
        return StoredPackageWithdrawal::query()
            ->where('verify_status', StoredPackageWithdrawal::VERIFY_VALID)
            ->pluck('release_id')
            ->unique()
            ->values()
            ->all();
    }

    /** @return IngestResult[] */
    public function reprocessQuarantine(int $now): array
    {
        return $this->pipeline->reprocessQuarantine($now);
    }

    public function statusSummary(): array
    {
        return [
            'releases_valid' => StoredPackageRelease::query()->where('verify_status', StoredPackageRelease::VERIFY_VALID)->whereNotIn('release_signer_cert_id', $this->certResolver->revokedCertIds())->count(),
            'releases_quarantined' => StoredPackageRelease::query()->where('verify_status', StoredPackageRelease::VERIFY_QUARANTINED)->count(),
            'withdrawals_valid' => StoredPackageWithdrawal::query()->where('verify_status', StoredPackageWithdrawal::VERIFY_VALID)->count(),
            'withdrawals_quarantined' => StoredPackageWithdrawal::query()->where('verify_status', StoredPackageWithdrawal::VERIFY_QUARANTINED)->count(),
        ];
    }
}
