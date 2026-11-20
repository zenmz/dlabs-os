<?php

namespace App\Licensing\Store;

use App\Events\EntitlementChanged;
use App\Licensing\License\LicenseFold;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\Models\StoredIssuerEvent;
use Illuminate\Support\Collection;

/** Materializes `LicenseFold::fold()` whenever a relevant valid event arrives; payloads are private so the caller supplies them. */
final class EntitlementCacheUpdater
{
    /** @param array<string, LicensePayload> $payloadsByCommitment keyed by LicensePayload::commitment() */
    public function recompute(string $licenseId, array $payloadsByCommitment, int $now): EntitlementCacheRecord
    {
        $rows = StoredIssuerEvent::query()
            ->where('status', StoredIssuerEvent::STATUS_VALID)
            ->get();

        $reachable = self::chainClosure($rows, array_keys($payloadsByCommitment));

        $chain = $rows
            ->filter(fn (StoredIssuerEvent $row) => isset($reachable[$row->license_commitment]))
            ->map(fn (StoredIssuerEvent $row) => [
                'event' => $row->toIssuerEvent(),
                'payload' => $payloadsByCommitment[$row->license_commitment] ?? null,
            ])
            ->values()->all();

        $entitlement = LicenseFold::fold($chain, $now);

        $previous = EntitlementCacheRecord::query()->find($licenseId);

        $record = EntitlementCacheRecord::updateOrCreate(
            ['license_id' => $licenseId],
            [
                'product_id' => $entitlement->productId,
                'node_pubkey' => $entitlement->nodePubkey,
                'kind' => $entitlement->kind,
                'state' => $entitlement->state->value,
                'effective_expiry' => $entitlement->effectiveExpiry,
                'reason_code' => $entitlement->reasonCode,
            ],
        );

        // Recompute runs per event; only dispatch when the state actually moved.
        $changed = $previous === null
            || $previous->state !== $record->state
            || $previous->effective_expiry !== $record->effective_expiry
            || $previous->reason_code !== $record->reason_code;

        if ($changed) {
            EntitlementChanged::dispatch($record->product_id ?? '', $licenseId, $record->state);
        }

        return $record;
    }

    /**
     * Commitments connected to this license through the public chain, starting from the held payload commitments.
     *
     * @param  Collection<int, StoredIssuerEvent>  $rows
     * @param  string[]  $roots
     * @return array<string, true>
     */
    private static function chainClosure($rows, array $roots): array
    {
        $reachable = array_fill_keys($roots, true);

        do {
            $grew = false;

            foreach ($rows as $row) {
                if ($row->replaces_commitment === null || isset($reachable[$row->license_commitment])) {
                    continue;
                }

                if (isset($reachable[$row->replaces_commitment])) {
                    $reachable[$row->license_commitment] = true;
                    $grew = true;
                }
            }
        } while ($grew);

        return $reachable;
    }
}
