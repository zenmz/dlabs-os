<?php

namespace App\Licensing\Runtime;

use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\LicenseCheckpointRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;

/** Derived `stale`/`forked` status; an indicator for display, never a gate for buyer runtime. */
final class LicenseFreshness
{
    /** Above this age the data is shown as stale; not a rejection threshold. */
    public const int STALE_AFTER_SECONDS = 86400;

    public function __construct(private readonly LicenseStore $store) {}

    public function summary(): array
    {
        $lastSync = $this->lastMeshSyncAt();
        $age = $lastSync === null ? null : max(0, time() - $lastSync);

        $forkedIssuers = $this->store->forkedIssuers();
        $forkedAuthorities = $this->store->forkedAuthorities();

        return [
            'last_mesh_sync_at' => $lastSync,
            'age_seconds' => $age,
            // Never synced counts as stale.
            'stale' => $lastSync === null || $age > self::STALE_AFTER_SECONDS,
            'stale_after_seconds' => self::STALE_AFTER_SECONDS,
            'forked' => $forkedIssuers !== [] || $forkedAuthorities !== [],
            'forked_issuers' => $forkedIssuers,
            'forked_authorities' => $forkedAuthorities,
        ];
    }

    /** Derived: latest checkpoint, else the latest ingested event. */
    public function lastMeshSyncAt(): ?int
    {
        $checkpoint = LicenseCheckpointRecord::query()->max('generated_at');

        if ($checkpoint !== null) {
            return (int) $checkpoint;
        }

        // max() returns the raw column value (a datetime string on SQLite), not Carbon.
        $latestEvent = max(
            $this->toTimestamp(StoredIssuerEvent::query()->max('updated_at')),
            $this->toTimestamp(StoredAuthorityEvent::query()->max('updated_at')),
        );

        return $latestEvent > 0 ? $latestEvent : null;
    }

    private function toTimestamp(mixed $value): int
    {
        if ($value === null) {
            return 0;
        }

        return is_numeric($value) ? (int) $value : (int) (strtotime((string) $value) ?: 0);
    }
}
