<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;

/** Mirrors `Catalog\CatalogIngestPipeline`: verify before persist; missing refs quarantine, invalid is rejected for good. */
final class PackageIngestPipeline
{
    public function __construct(private readonly PackageVerifier $verifier) {}

    public function ingestRelease(PackageRelease $release, int $now): IngestResult
    {
        if ($release->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('unknown network_id');
        }
        if ($release->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('unknown schema_version');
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
            return IngestResult::invalid($result->reason ?? 'PackageRelease rejected by verifier.');
        }

        StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    public function ingestWithdrawal(PackageWithdrawal $withdrawal, int $now): IngestResult
    {
        if ($withdrawal->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('unknown network_id');
        }
        if ($withdrawal->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('unknown schema_version');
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
            return IngestResult::invalid($result->reason ?? 'PackageWithdrawal rejected by verifier.');
        }

        StoredPackageWithdrawal::fromPackageWithdrawal($withdrawal, StoredPackageWithdrawal::VERIFY_VALID)->save();

        return IngestResult::valid($contentHash);
    }

    /**
     * Repeats until no progress; rows that turn invalid are restored as quarantined instead of dropped.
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
     * Withdrawals are deliberately not purged: they need not share the release's cert, so deleting one could revive a withdrawn release.
     *
     * @return int number of releases deleted
     */
    public function purgeRevokedCert(string $certId): int
    {
        return StoredPackageRelease::query()->where('release_signer_cert_id', $certId)->delete();
    }
}
