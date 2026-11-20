<?php

namespace App\Plugins\DMarket\Package;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderRecords;
use App\Services\P2pService;

/** Buyer-pull delivery of artifact bytes for purchased packages; never installs (that is `PackageInstaller`). */
final class PackageDeliveryService
{
    public function __construct(
        private readonly PackageStore $packages,
        private readonly ArtifactFetcher $fetcher,
        private readonly P2pService $p2p,
    ) {}

    /** Newest verified, non-withdrawn release matching the host platform. */
    public function pickRelease(string $productId): ?PackageRelease
    {
        return $this->packages->installableReleases($productId, PackagePlatform::current())[0] ?? null;
    }

    /** Automatic path for a just-approved buyer order. */
    public function deliverForOrder(OrderRecord $record): PackageDelivery
    {
        $productId = (string) (((array) ($record->request_json ?? []))['requested_product_id'] ?? '');
        $release = $productId === '' ? null : $this->pickRelease($productId);

        if ($release === null) {
            // not permanent: release metadata rides the catalog feed and may still be in flight or quarantined
            return $this->record($record, new PackageDelivery(
                state: PackageDelivery::STATE_PENDING,
                // an empty product is bad order data; a missing release is the common just-after-approve state
                retryable: $productId !== '',
                reason: $productId === ''
                    ? 'This order does not name the purchased product.'
                    : "No verified release for {$productId} matches this platform yet.",
                updatedAt: time(),
            ));
        }

        $seller = OrderRecords::counterpartyOf($record);

        return $this->deliver($release, peers: $seller === '' ? [] : [$seller], record: $record);
    }

    /**
     * Never throws: always returns a record so callers can show the failure reason.
     * `$record` is optional since a package may be owned without a local order.
     *
     * @param  string[]  $peers
     */
    public function deliver(PackageRelease $release, array $peers = [], ?OrderRecord $record = null): PackageDelivery
    {
        // mark "pulling" first so a process dying mid-pull still leaves a trace
        if ($record !== null && PackageDelivery::of($record) === null) {
            $this->record($record, new PackageDelivery(
                state: PackageDelivery::STATE_PENDING,
                retryable: true,
                releaseId: $release->releaseId,
                artifactHash: $release->artifactHash,
                version: $release->version,
                reason: 'Bytes are being pulled.',
                updatedAt: time(),
            ));
        }

        $result = $this->fetcher->fetch($release, peers: $peers);

        $delivery = new PackageDelivery(
            state: $result->ok ? PackageDelivery::STATE_VERIFIED : PackageDelivery::STATE_FAILED,
            retryable: ! $result->ok && $result->unreachable,
            releaseId: $release->releaseId,
            artifactHash: $release->artifactHash,
            version: $release->version,
            reason: $result->reason,
            source: $result->source,
            attempts: $result->attempts,
            updatedAt: time(),
        );

        return $record === null ? $delivery : $this->record($record, $delivery);
    }

    // A recorded success is kept while its bytes remain (including its origin), so a later concurrent failure cannot overwrite it.
    private function record(OrderRecord $record, PackageDelivery $delivery): PackageDelivery
    {
        // another writer may have touched the order since it was loaded
        $record->refresh();
        $previous = PackageDelivery::of($record);

        $previousStillHolds = $previous?->state === PackageDelivery::STATE_VERIFIED
            && $previous->artifactHash !== null
            && $previous->artifactHash === $delivery->artifactHash
            && $this->p2p->blobHas($previous->artifactHash);

        if ($previousStillHolds && ($delivery->state !== PackageDelivery::STATE_VERIFIED || $delivery->source === ArtifactFetcher::SOURCE_LOCAL)) {
            return $previous;
        }

        $delivery->writeTo($record);

        return $delivery;
    }
}
