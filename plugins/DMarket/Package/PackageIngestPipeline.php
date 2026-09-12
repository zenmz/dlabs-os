<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;

/**
 * Ingest release package (40-package-delivery.md) — mirror
 * `Catalog\CatalogIngestPipeline`: verifikasi SEBELUM persist; cert/produk
 * rujukan belum tiba → QUARANTINE (bisa sembuh lewat catch-up);
 * signature/scope/kosakata invalid → DITOLAK PERMANEN, tidak dipersist.
 *
 * Withdrawal yang tiba SEBELUM release-nya juga di-quarantine (bukan ditolak)
 * — urutan kedatangan di gossip feed tidak dijamin, dan menolaknya permanen
 * akan membuat penarikan keamanan hilang begitu saja.
 */
final class PackageIngestPipeline
{
    public function __construct(private readonly PackageVerifier $verifier) {}

    public function ingestRelease(PackageRelease $release, int $now): IngestResult
    {
        if ($release->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('network_id tidak dikenal');
        }
        if ($release->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('schema_version tidak dikenal');
        }

        $contentHash = $release->contentHash();
        if (StoredPackageRelease::query()->whereKey($contentHash)->exists()) {
            return IngestResult::duplicate($contentHash);
        }

        $productRow = StoredProductDefinition::query()
            ->where('product_id', $release->productId)
            ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
            ->orderByDesc('catalog_version')
            ->first();

        if ($productRow === null) {
            $missingRefs = ['product:'.$release->productId];
            StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_QUARANTINED, $missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $missingRefs));
        }

        $result = $this->verifier->verifyRelease($release, $productRow->toProductDefinition(), $now);

        if ($result->isMissing()) {
            StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_QUARANTINED, $result->missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $result->missingRefs));
        }

        if (! $result->valid) {
            return IngestResult::invalid($result->reason ?? 'PackageRelease ditolak verifier.');
        }

        StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    public function ingestWithdrawal(PackageWithdrawal $withdrawal, int $now): IngestResult
    {
        if ($withdrawal->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('network_id tidak dikenal');
        }
        if ($withdrawal->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('schema_version tidak dikenal');
        }

        $contentHash = $withdrawal->contentHash();
        if (StoredPackageWithdrawal::query()->whereKey($contentHash)->exists()) {
            return IngestResult::duplicate($contentHash);
        }

        $releaseRow = StoredPackageRelease::query()
            ->where('release_id', $withdrawal->releaseId)
            ->where('verify_status', StoredPackageRelease::VERIFY_VALID)
            ->first();

        if ($releaseRow === null) {
            $missingRefs = ['release:'.$withdrawal->releaseId];
            StoredPackageWithdrawal::fromPackageWithdrawal($withdrawal, StoredPackageWithdrawal::VERIFY_QUARANTINED, $missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $missingRefs));
        }

        $result = $this->verifier->verifyWithdrawal($withdrawal, $releaseRow->toPackageRelease(), $now);

        if ($result->isMissing()) {
            StoredPackageWithdrawal::fromPackageWithdrawal($withdrawal, StoredPackageWithdrawal::VERIFY_QUARANTINED, $result->missingRefs)->save();

            return IngestResult::quarantined($contentHash, implode(',', $result->missingRefs));
        }

        if (! $result->valid) {
            return IngestResult::invalid($result->reason ?? 'PackageWithdrawal ditolak verifier.');
        }

        StoredPackageWithdrawal::fromPackageWithdrawal($withdrawal, StoredPackageWithdrawal::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    /**
     * Reprocess baris quarantined (cert/produk/release yang dinanti sudah tiba) —
     * ULANGI sampai tak ada progres lagi, pola sama `CatalogIngestPipeline`.
     *
     * Baris yang ternyata INVALID saat diproses ulang di-restore apa adanya
     * (tetap quarantined) alih-alih hilang — beda dari pipeline katalog yang
     * menghapus dulu lalu membuang hasil invalid.
     *
     * @return IngestResult[]
     */
    public function reprocessQuarantine(int $now): array
    {
        $all = [];

        do {
            $progressed = false;

            foreach (StoredPackageRelease::query()->where('verify_status', StoredPackageRelease::VERIFY_QUARANTINED)->get() as $row) {
                $release = $row->toPackageRelease();
                $row->delete();
                $result = $this->ingestRelease($release, $now);
                if ($result->outcome === IngestOutcome::Invalid) {
                    StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_QUARANTINED, [$result->reason ?? 'invalid'])->save();
                }
                $all[] = $result;
                $progressed = $progressed || $result->outcome === IngestOutcome::Valid;
            }

            foreach (StoredPackageWithdrawal::query()->where('verify_status', StoredPackageWithdrawal::VERIFY_QUARANTINED)->get() as $row) {
                $withdrawal = $row->toPackageWithdrawal();
                $row->delete();
                $result = $this->ingestWithdrawal($withdrawal, $now);
                if ($result->outcome === IngestOutcome::Invalid) {
                    StoredPackageWithdrawal::fromPackageWithdrawal($withdrawal, StoredPackageWithdrawal::VERIFY_QUARANTINED, [$result->reason ?? 'invalid'])->save();
                }
                $all[] = $result;
                $progressed = $progressed || $result->outcome === IngestOutcome::Valid;
            }
        } while ($progressed);

        return $all;
    }

    /**
     * Sapu release milik cert release-signer yang baru dicabut — mirror
     * `CatalogIngestPipeline::purgeRevokedCert()`, dipanggil dari
     * `App\Plugins\DMarket\Listeners\PurgeRevokedCertArtifacts`.
     *
     * WITHDRAWAL SENGAJA TIDAK IKUT DISAPU. `PackageVerifier::verifyWithdrawal()`
     * tidak mengharuskan withdrawal ditandatangani cert yang sama dengan
     * release-nya, jadi menghapus withdrawal milik cert yang dicabut bisa
     * MENGHIDUPKAN KEMBALI release (dari cert lain yang masih hidup) yang sudah
     * ditarik — fail-open, persis kebalikan dari tujuan gerbang ini. Penarikan
     * adalah aksi keamanan yang sudah terjadi; mencabut cert penandatangannya
     * belakangan tidak membatalkannya.
     *
     * @return int jumlah release terhapus
     */
    public function purgeRevokedCert(string $certId): int
    {
        return StoredPackageRelease::query()->where('release_signer_cert_id', $certId)->delete();
    }
}
