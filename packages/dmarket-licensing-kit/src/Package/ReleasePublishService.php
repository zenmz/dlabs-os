<?php

namespace DLabs\DMarketLicensingKit\Package;

use App\Licensing\Catalog\CatalogTopic;
use App\Licensing\DomainSeparation;
use App\Licensing\Package\PackageIngestPipeline;
use App\Licensing\Package\PackageRelease;
use App\Licensing\Package\PackageWireCodec;
use App\Licensing\Package\PackageWithdrawal;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\IngestResult;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use RuntimeException;

/**
 * Orkestrasi publish release package (40-package-delivery.md) — pola identik
 * `Catalog\CatalogPublishService`: simpan artifact content-addressed → sign →
 * ingest lokal (dogfood: penerbit tunduk verifikasi yang sama persis dengan
 * buyer) → broadcast lewat feed MarketStore.
 *
 * Feed yang dipakai SENGAJA `CatalogTopic` (bukan topic baru) — lihat docblock
 * `PackageWireCodec`. `feedSubscribe()` dipanggil sebelum `feedAppend()` dengan
 * alasan yang sama seperti katalog: append saja tidak membuat node ini
 * melayani sync balik ke buyer yang catch-up.
 *
 * Byte artifact TIDAK ikut feed — feed cuma membawa metadata signed. Byte
 * disediakan di blob store daemon (`ArtifactStore::materializeToBlobStore()`)
 * supaya penerima menariknya lewat `POST /blobs/pull`, jalur terpisah yang
 * hanya berjalan kalau ada yang benar-benar meminta.
 */
final class ReleasePublishService
{
    /**
     * Cermin `MAX_BLOB` di kernel (`daemons/p2p/src/blob.rs`). Disalin, bukan
     * di-import: Rust adalah kernel tanpa semantik domain, dan PHP tak punya
     * jalan membacanya saat runtime. Kalau angka di sana berubah, ubah di sini.
     */
    public const int MAX_TRANSFERABLE_BYTES = 64 * 1024 * 1024;

    public function __construct(
        private readonly P2pService $p2p,
        private readonly PackageIngestPipeline $pipeline,
        private readonly ArtifactStore $artifacts,
    ) {}

    /**
     * @param  string  $sourceZipPath  path zip hasil `plugin:pack`/`widget:pack`
     */
    public function publish(
        string $releaseId,
        string $productId,
        string $version,
        string $sourceZipPath,
        string $artifactFormat,
        string $platform,
        string $minKernel,
        ?string $maxKernel,
        string $sourceProtection,
        string $releaseSignerCertId,
        UnlockedKey $releaseKey,
        int $now,
    ): PackageRelease {
        $stored = $this->artifacts->store($sourceZipPath);

        // Tolak di sini, bukan nanti di pembeli. Kernel blob menolak apa pun di
        // atas `MAX_BLOB` (daemons/p2p/src/blob.rs), jadi artifact sebesar ini
        // bisa ditandatangani dan disiarkan dengan sempurna lalu MUSTAHIL ditarik
        // siapa pun — kegagalannya muncul di pihak yang tak bisa memperbaikinya
        // (mis. artifact 73 MB lolos publish tapi ditolak HTTP 400 saat ditarik).
        if ($stored->artifactSize > self::MAX_TRANSFERABLE_BYTES) {
            throw new RuntimeException(sprintf(
                'Artifact %s byte melebihi batas transfer kernel (%s byte) — takkan bisa ditarik pembeli mana pun. Pecah paketnya atau kecilkan isinya.',
                number_format($stored->artifactSize),
                number_format(self::MAX_TRANSFERABLE_BYTES),
            ));
        }

        $unsigned = new PackageRelease(
            networkId: DomainSeparation::NETWORK_ID,
            releaseId: $releaseId,
            productId: $productId,
            version: $version,
            artifactHash: $stored->artifactHash,
            artifactSize: $stored->artifactSize,
            artifactFormat: $artifactFormat,
            platform: $platform,
            minKernel: $minKernel,
            maxKernel: $maxKernel,
            manifestHash: $stored->manifestHash,
            sourceProtection: $sourceProtection,
            releaseSignerCertId: $releaseSignerCertId,
            issuedAt: $now,
        );

        $signed = $unsigned->withSignature($releaseKey->sign($unsigned->signingBytes()));

        $result = $this->pipeline->ingestRelease($signed, $now);
        $this->assertPublishable($result, 'PackageRelease', $releaseId);

        // Sediakan byte SEBELUM broadcast — begitu metadata menyebar, peer boleh
        // langsung menarik; kalau urutannya dibalik ada jendela waktu di mana
        // release terlihat ada tapi byte-nya belum bisa diambil.
        $this->artifacts->materializeToBlobStore($stored->artifactHash, $this->blobDir());
        // Sematkan supaya housekeeping kernel (kuota/TTL/LRU `incoming/`) tak pernah menyapunya.
        // Byte ini adalah janji ke tiap pembeli yang belum menarik, dan umurnya bisa jauh lebih
        // panjang dari lampiran chat mana pun. Pin dipasang di SINI, bukan di `ArtifactStore` —
        // kelas itu murni filesystem, menyuntikkan P2pService ke sana mencemari lapisan yang
        // sengaja bersih dari dependensi daemon.
        $this->p2p->blobPin($stored->artifactHash);

        $this->broadcast(PackageWireCodec::encodeRelease($signed));

        return $signed;
    }

    public function withdraw(
        string $withdrawalId,
        string $releaseId,
        string $reasonCode,
        string $releaseSignerCertId,
        UnlockedKey $releaseKey,
        int $now,
    ): PackageWithdrawal {
        $unsigned = new PackageWithdrawal(
            networkId: DomainSeparation::NETWORK_ID,
            withdrawalId: $withdrawalId,
            releaseId: $releaseId,
            reasonCode: $reasonCode,
            issuedAt: $now,
            releaseSignerCertId: $releaseSignerCertId,
        );

        $signed = $unsigned->withSignature($releaseKey->sign($unsigned->signingBytes()));

        $result = $this->pipeline->ingestWithdrawal($signed, $now);
        $this->assertPublishable($result, 'PackageWithdrawal', $withdrawalId);

        $this->broadcast(PackageWireCodec::encodeWithdrawal($signed));

        return $signed;
    }

    private function blobDir(): string
    {
        return (string) config('p2p.blob_dir');
    }

    private function broadcast(array $envelope): void
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, CatalogTopic::APP, $envelope);
    }

    private function assertPublishable(IngestResult $result, string $objectLabel, string $id): void
    {
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("{$objectLabel} {$id} ditolak pipeline ingest lokal: {$result->reason}");
        }
        if ($result->outcome === IngestOutcome::Quarantined) {
            throw new RuntimeException("{$objectLabel} {$id} di-quarantine pipeline ingest lokal (missing_refs: {$result->reason}) — cert release signer/produk rujukan belum dikenal lokal.");
        }
    }
}
