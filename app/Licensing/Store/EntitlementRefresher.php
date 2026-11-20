<?php

namespace App\Licensing\Store;

use App\Licensing\License\PayloadVault;
use App\Licensing\Store\Models\StoredIssuerEvent;

/** Links newly validated feed events to the entitlement cache, so a revocation closes the gate without a re-sent bundle. */
final class EntitlementRefresher
{
    public function __construct(
        private readonly PayloadVault $vault,
        private readonly EntitlementCacheUpdater $updater,
    ) {}

    /** @param string[] $eventHashes events that just became `valid` (including ones released from quarantine) */
    public function refresh(array $eventHashes, int $now): void
    {
        $licenseIds = [];

        foreach ($eventHashes as $hash) {
            $commitment = StoredIssuerEvent::query()
                ->whereKey($hash)
                ->where('status', StoredIssuerEvent::STATUS_VALID)
                ->value('license_commitment');

            if ($commitment === null) {
                continue;
            }

            $licenseId = $this->licenseIdBehind($commitment);
            if ($licenseId !== null) {
                $licenseIds[$licenseId] = true;
            }
        }

        foreach (array_keys($licenseIds) as $licenseId) {
            $this->updater->recompute($licenseId, $this->vault->payloadsFor($licenseId), $now);
        }
    }

    /** Walks the public chain backward to a commitment whose payload is held; one step is not enough after an unseen renew. */
    private function licenseIdBehind(string $commitment): ?string
    {
        $seen = [];

        while (! isset($seen[$commitment])) {
            $seen[$commitment] = true;

            $licenseId = $this->vault->licenseIdForCommitment($commitment);
            if ($licenseId !== null) {
                return $licenseId;
            }

            $previous = StoredIssuerEvent::query()
                ->where('license_commitment', $commitment)
                ->where('status', StoredIssuerEvent::STATUS_VALID)
                ->value('replaces_commitment');

            if ($previous === null) {
                return null;
            }

            $commitment = $previous;
        }

        return null;
    }
}
