<?php

namespace App\Licensing\Store;

use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\Models\LicenseCheckpointRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Verifier\ForkDetector;

/** Query facade: per-issuer tip, forked issuers/authorities, and quarantine reprocessing (repeated until no progress, to catch chained unlocks). */
final class LicenseStore
{
    public function __construct(
        private readonly LicenseIngestPipeline $issuerPipeline,
        private readonly AuthorityIngestPipeline $authorityPipeline,
    ) {}

    public function tipFor(string $issuerPubkey): ?StoredIssuerEvent
    {
        return StoredIssuerEvent::query()
            ->where('issuer_pubkey', $issuerPubkey)
            ->where('status', StoredIssuerEvent::STATUS_VALID)
            ->orderByDesc('sequence')
            ->first();
    }

    /** Materialized entitlement for one product_id, if any. */
    public function entitlementFor(string $productId): ?EntitlementCacheRecord
    {
        return EntitlementCacheRecord::query()
            ->where('product_id', $productId)
            ->first();
    }

    /** @return string[] issuer_pubkey with fork evidence */
    public function forkedIssuers(): array
    {
        $forked = [];
        foreach ($this->distinctValid(StoredIssuerEvent::class, 'issuer_pubkey') as $pubkey) {
            $events = StoredIssuerEvent::query()
                ->where('issuer_pubkey', $pubkey)->where('status', StoredIssuerEvent::STATUS_VALID)->get()
                ->map(fn (StoredIssuerEvent $r) => $r->toIssuerEvent())->all();

            if (ForkDetector::hasFork(ForkDetector::detectIssuerForks($events))) {
                $forked[] = $pubkey;
            }
        }

        return $forked;
    }

    /** @return string[] authority_id with governance fork evidence */
    public function forkedAuthorities(): array
    {
        $forked = [];
        foreach ($this->distinctValid(StoredAuthorityEvent::class, 'authority_id') as $authorityId) {
            $events = StoredAuthorityEvent::query()
                ->where('authority_id', $authorityId)->where('status', StoredAuthorityEvent::STATUS_VALID)->get()
                ->map(fn (StoredAuthorityEvent $r) => $r->toAuthorityEvent())->all();

            if (ForkDetector::hasFork(ForkDetector::detectAuthorityForks($events))) {
                $forked[] = $authorityId;
            }
        }

        return $forked;
    }

    /** @return IngestResult[] */
    public function reprocessQuarantine(): array
    {
        $all = [];

        do {
            $progressed = false;

            foreach (StoredIssuerEvent::query()->where('status', StoredIssuerEvent::STATUS_QUARANTINED)->get() as $row) {
                $event = $row->toIssuerEvent();
                $row->delete();
                $result = $this->issuerPipeline->ingest($event);
                $all[] = $result;
                $progressed = $progressed || $result->outcome === IngestOutcome::Valid;
            }

            foreach (StoredAuthorityEvent::query()->where('status', StoredAuthorityEvent::STATUS_QUARANTINED)->get() as $row) {
                $event = $row->toAuthorityEvent();
                $row->delete();
                $result = $this->authorityPipeline->ingest($event);
                $all[] = $result;
                $progressed = $progressed || $result->outcome === IngestOutcome::Valid;
            }
        } while ($progressed);

        return $all;
    }

    public function statusSummary(): array
    {
        return [
            'issuer_events_valid' => StoredIssuerEvent::query()->where('status', StoredIssuerEvent::STATUS_VALID)->count(),
            'issuer_events_quarantined' => StoredIssuerEvent::query()->where('status', StoredIssuerEvent::STATUS_QUARANTINED)->count(),
            'authority_events_valid' => StoredAuthorityEvent::query()->where('status', StoredAuthorityEvent::STATUS_VALID)->count(),
            'authority_events_quarantined' => StoredAuthorityEvent::query()->where('status', StoredAuthorityEvent::STATUS_QUARANTINED)->count(),
            // Included here so the node's held licenses can be listed without knowing product names.
            'entitlements' => EntitlementCacheRecord::query()
                ->orderBy('product_id')
                ->get(['license_id', 'product_id', 'node_pubkey', 'kind', 'state', 'effective_expiry', 'reason_code'])
                ->all(),
            'forked_issuers' => $this->forkedIssuers(),
            'forked_authorities' => $this->forkedAuthorities(),
            'latest_checkpoint' => LicenseCheckpointRecord::query()->orderByDesc('generated_at')->first(),
        ];
    }

    private function distinctValid(string $modelClass, string $column): array
    {
        return $modelClass::query()->where('status', 'valid')->distinct()->pluck($column)->all();
    }
}
