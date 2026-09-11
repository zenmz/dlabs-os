<?php

namespace DLabs\DMarketLicensingKit\Package;

use App\Licensing\Package\ArtifactInspector;
use RuntimeException;

/**
 * Penyimpanan artifact release content-addressed di
 * `storage/app/dmarket/artifacts/{sha256}.zip` (40-package-delivery.md
 * "admin/reseller wajib menyimpan artifact yang mereka jual").
 *
 * Content-addressed = idempoten secara alami: publish ulang bytes yang sama
 * menghasilkan path yang sama dan tidak menyalin dua kali. Nama file TIDAK
 * PERNAH berasal dari input user — selalu hash bytes-nya sendiri, jadi tak ada
 * jalur path traversal lewat nama file yang di-upload.
 */
final class ArtifactStore
{
    public function __construct(
        private readonly string $baseDir,
        private readonly ArtifactInspector $inspector = new ArtifactInspector,
    ) {}

    public function store(string $sourceZipPath): StoredArtifact
    {
        // sha256/ukuran/manifest_hash dihitung `ArtifactInspector` CORE — cara baca
        // yang sama persis dipakai penerima saat memverifikasi byte, jadi tak ada
        // celah "hash beda karena dibaca beda".
        $facts = $this->inspector->inspect($sourceZipPath);

        $target = $this->pathFor($facts['artifact_hash']);
        if (! is_dir($this->baseDir) && ! mkdir($this->baseDir, 0775, true) && ! is_dir($this->baseDir)) {
            throw new RuntimeException("Gagal membuat direktori artifact: {$this->baseDir}");
        }

        if (! is_file($target) && ! copy($sourceZipPath, $target)) {
            throw new RuntimeException("Gagal menyalin artifact ke {$target}");
        }

        return new StoredArtifact(
            artifactHash: $facts['artifact_hash'],
            artifactSize: $facts['artifact_size'],
            manifestHash: $facts['manifest_hash'],
            path: $target,
            manifest: $facts['manifest'],
        );
    }

    /**
     * Sediakan byte artifact di blob store daemon supaya peer lain bisa MENARIKNYA
     * (`POST /blobs/pull`) — kernel melayani pull dari direktori itu, jadi tanpa
     * langkah ini metadata release menyebar tapi byte-nya tak pernah bisa diambil
     * siapa pun.
     *
     * Hardlink dulu (dua-duanya di bawah `storage/`, jadi nol byte tambahan),
     * fallback copy kalau beda filesystem. Idempoten: nama file = sha256 konten.
     *
     * Salinan ini SENGAJA bukan sumber kebenaran — `daemon:sync --purge` menghapus
     * `storage/daemons/{slug}` seisinya, dan artifact yang dijual penerbit tak boleh
     * ikut lenyap karena itu. Bisa dibangun ulang kapan saja dari `baseDir`.
     */
    public function materializeToBlobStore(string $artifactHash, string $blobDir): string
    {
        $source = $this->pathFor($artifactHash);
        if (! is_file($source)) {
            throw new RuntimeException("Artifact {$artifactHash} tak ada di store penerbit — tak bisa disediakan untuk ditarik peer.");
        }

        if (! is_dir($blobDir) && ! mkdir($blobDir, 0775, true) && ! is_dir($blobDir)) {
            throw new RuntimeException("Gagal membuat direktori blob store: {$blobDir}");
        }

        $target = rtrim($blobDir, '/').'/'.$artifactHash;
        if (! is_file($target) && ! @link($source, $target) && ! copy($source, $target)) {
            throw new RuntimeException("Gagal menyediakan artifact di blob store: {$target}");
        }

        // Kernel menyajikan mime dari file pendamping ini saat `GET /blobs/{id}`.
        $mimePath = $target.'.mime';
        if (! is_file($mimePath)) {
            file_put_contents($mimePath, 'application/zip');
        }

        return $target;
    }

    public function pathFor(string $artifactHash): string
    {
        return rtrim($this->baseDir, '/').'/'.$artifactHash.'.zip';
    }

    public function has(string $artifactHash): bool
    {
        return is_file($this->pathFor($artifactHash));
    }
}
