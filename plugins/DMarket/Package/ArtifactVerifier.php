<?php

namespace App\Plugins\DMarket\Package;

use App\Plugins\DMarket\Catalog\CatalogVerifyResult;
use RuntimeException;

/** Checks artifact bytes against a metadata-verified `PackageRelease`; the byte source never matters. */
final class ArtifactVerifier
{
    public function __construct(
        private readonly ArtifactInspector $inspector,
        private readonly PackageStore $packages,
    ) {}

    /**
     * @param  string  $platform  receiving host platform (`PackagePlatform::current()`)
     * @param  string  $kernelVersion  installed kernel version (`config('workspace.kernel_version')`)
     */
    public function verify(PackageRelease $release, string $zipPath, string $platform, string $kernelVersion): CatalogVerifyResult
    {
        // checked first so withdrawn bytes are never treated as a mere compatibility issue
        if ($this->packages->isWithdrawn($release->releaseId)) {
            return CatalogVerifyResult::invalid('Release was withdrawn by the publisher (PackageWithdrawal) — new installs are blocked.');
        }

        try {
            $facts = $this->inspector->inspect($zipPath);
        } catch (RuntimeException $e) {
            return CatalogVerifyResult::invalid('Artifact unreadable: '.$e->getMessage());
        }

        if (! hash_equals($release->artifactHash, $facts['artifact_hash'])) {
            return CatalogVerifyResult::invalid('Byte sha256 does not match the publisher-signed artifact_hash.');
        }

        if ($facts['artifact_size'] !== $release->artifactSize) {
            return CatalogVerifyResult::invalid("Byte size ({$facts['artifact_size']}) does not match artifact_size ({$release->artifactSize}).");
        }

        if (! hash_equals($release->manifestHash, $facts['manifest_hash'])) {
            return CatalogVerifyResult::invalid('manifest_hash mismatch — the manifest.json inside the zip is not the signed one.');
        }

        $manifest = $facts['manifest'];

        // legacy manifests without product_id fall back to the catalog convention `plugin:{slug}`/`widget:{slug}`
        $manifestProductId = $manifest['product_id'] ?? $this->productIdFromSlug($release->artifactFormat, (string) $manifest['slug']);
        if ($manifestProductId !== $release->productId) {
            return CatalogVerifyResult::invalid("Manifest product_id ({$manifestProductId}) does not match release ({$release->productId}).");
        }

        if (! $release->runsOn($platform)) {
            return CatalogVerifyResult::invalid("This release targets platform {$release->platform}, this host is {$platform}.");
        }

        $compat = $this->verifyKernelCompatibility($release, $kernelVersion);
        if (! $compat->valid) {
            return $compat;
        }

        return CatalogVerifyResult::ok();
    }

    // the range comes from the signed release, not the manifest `compat`
    private function verifyKernelCompatibility(PackageRelease $release, string $kernelVersion): CatalogVerifyResult
    {
        if (version_compare($kernelVersion, $release->minKernel, '<')) {
            return CatalogVerifyResult::invalid("Requires kernel >= {$release->minKernel}, installed {$kernelVersion}.");
        }

        if ($release->maxKernel !== null && version_compare($kernelVersion, $release->maxKernel, '>')) {
            return CatalogVerifyResult::invalid("This release only supports kernel <= {$release->maxKernel}, installed {$kernelVersion}.");
        }

        return CatalogVerifyResult::ok();
    }

    private function productIdFromSlug(string $artifactFormat, string $slug): string
    {
        return $artifactFormat === PackageRelease::FORMAT_WIDGET_ZIP ? "widget:{$slug}" : "plugin:{$slug}";
    }
}
