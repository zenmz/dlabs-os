<?php

namespace App\Licensing\Store;

use App\Licensing\License\PayloadVault;
use App\Licensing\Store\Models\StoredIssuerEvent;

/**
 * Penghubung antara event yang baru tervalidasi di feed dan cache entitlement.
 *
 * Tanpa ini `EntitlementCacheUpdater` cuma punya satu pemicu — kedatangan
 * `LicenseBundle` lewat mailbox — sehingga pencabutan yang sudah tiba di feed
 * tak pernah menutup gerbang sampai penjual berbaik hati mengirim ulang bundle.
 */
final class EntitlementRefresher
{
    public function __construct(
        private readonly PayloadVault $vault,
        private readonly EntitlementCacheUpdater $updater,
    ) {}

    /** @param string[] $eventHashes event yang baru jadi `valid` (termasuk yang lepas dari quarantine) */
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

    /**
     * Susuri rantai publik mundur sampai menyentuh commitment yang payload-nya
     * dipegang. Satu langkah tidak cukup: pencabutan yang datang sesudah renew
     * yang bundle-nya tak pernah tiba menunjuk commitment renew, bukan issue.
     */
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
