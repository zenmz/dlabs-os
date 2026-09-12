<?php

namespace App\Plugins\DMarket\Package;

use App\Plugins\DMarket\Catalog\CatalogVerifyResult;
use RuntimeException;

/**
 * Verifikasi BYTE artifact terhadap `PackageRelease` yang sudah terverifikasi
 * kriptografis (40-package-delivery.md §"Install safety").
 *
 * Pembagian tugas yang tak boleh dikaburkan:
 * - `PackageVerifier`  → apakah METADATA-nya sah (cert release signer, revocation,
 *   root-signed, scope produk, signature objek);
 * - `ArtifactVerifier` (ini) → apakah BYTE yang mendarat benar-benar byte yang
 *   dijanjikan metadata itu, dan apakah ia boleh dipasang di mesin ini.
 *
 * Karena itu byte dari sumber mana pun — P2P, mirror, HTTPS, file manual —
 * menghasilkan keputusan identik: asal byte tak pernah jadi bahan pertimbangan
 * (G7b). Fail-closed & pure: kembalikan `CatalogVerifyResult`, jangan throw
 * (kecuali file benar-benar tak terbaca, itu bukan keputusan verifikasi).
 */
final class ArtifactVerifier
{
    public function __construct(
        private readonly ArtifactInspector $inspector,
        private readonly PackageStore $packages,
    ) {}

    /**
     * @param  string  $platform  platform host penerima (`PackagePlatform::current()`)
     * @param  string  $kernelVersion  versi kernel terpasang (`config('workspace.kernel_version')`)
     */
    public function verify(PackageRelease $release, string $zipPath, string $platform, string $kernelVersion): CatalogVerifyResult
    {
        // Release yang sudah DITARIK tak boleh dipasang baru — pemeriksaan pertama,
        // supaya byte withdrawn tak sempat dianggap "cuma soal kompatibilitas".
        // (Yang sudah terlanjur terpasang TIDAK dihapus — itu keputusan lain,
        // lihat 40-package-delivery.md.)
        if ($this->packages->isWithdrawn($release->releaseId)) {
            return CatalogVerifyResult::invalid('Release sudah ditarik penerbit (PackageWithdrawal) — install baru diblokir.');
        }

        try {
            $facts = $this->inspector->inspect($zipPath);
        } catch (RuntimeException $e) {
            return CatalogVerifyResult::invalid('Artifact tak terbaca: '.$e->getMessage());
        }

        if (! hash_equals($release->artifactHash, $facts['artifact_hash'])) {
            return CatalogVerifyResult::invalid('sha256 byte tak cocok artifact_hash yang ditandatangani penerbit.');
        }

        if ($facts['artifact_size'] !== $release->artifactSize) {
            return CatalogVerifyResult::invalid("Ukuran byte ({$facts['artifact_size']}) tak cocok artifact_size ({$release->artifactSize}).");
        }

        if (! hash_equals($release->manifestHash, $facts['manifest_hash'])) {
            return CatalogVerifyResult::invalid('manifest_hash tak cocok — isi manifest.json di dalam zip bukan yang ditandatangani.');
        }

        $manifest = $facts['manifest'];

        // product_id di manifest WAJIB sama dgn release & entitlement
        // (40-package-delivery.md §"License vs install"). Manifest lama tanpa
        // product_id ditoleransi: dicocokkan lewat slug sesuai konvensi katalog
        // `plugin:{slug}`/`widget:{slug}`.
        $manifestProductId = $manifest['product_id'] ?? $this->productIdFromSlug($release->artifactFormat, (string) $manifest['slug']);
        if ($manifestProductId !== $release->productId) {
            return CatalogVerifyResult::invalid("product_id manifest ({$manifestProductId}) tak cocok release ({$release->productId}).");
        }

        if (! $release->runsOn($platform)) {
            return CatalogVerifyResult::invalid("Release ini untuk platform {$release->platform}, host ini {$platform}.");
        }

        $compat = $this->verifyKernelCompatibility($release, $kernelVersion);
        if (! $compat->valid) {
            return $compat;
        }

        return CatalogVerifyResult::ok();
    }

    /**
     * Rentang kernel diambil dari `PackageRelease` yang DITANDATANGANI, bukan dari
     * `compat` di manifest — manifest ikut dilindungi `manifest_hash`, tapi rentang
     * yang mengikat secara kontraktual adalah yang ditandatangani penerbit.
     */
    private function verifyKernelCompatibility(PackageRelease $release, string $kernelVersion): CatalogVerifyResult
    {
        if (version_compare($kernelVersion, $release->minKernel, '<')) {
            return CatalogVerifyResult::invalid("Butuh kernel >= {$release->minKernel}, terpasang {$kernelVersion}.");
        }

        if ($release->maxKernel !== null && version_compare($kernelVersion, $release->maxKernel, '>')) {
            return CatalogVerifyResult::invalid("Release ini hanya untuk kernel <= {$release->maxKernel}, terpasang {$kernelVersion}.");
        }

        return CatalogVerifyResult::ok();
    }

    private function productIdFromSlug(string $artifactFormat, string $slug): string
    {
        return $artifactFormat === PackageRelease::FORMAT_WIDGET_ZIP ? "widget:{$slug}" : "plugin:{$slug}";
    }
}
