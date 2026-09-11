<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\Entitlement;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicenseBundle;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\EntitlementCacheUpdater;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseIngestPipeline;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use RuntimeException;

/**
 * Verifikasi `LicenseBundle` 100% OFFLINE (TANPA `P2pService` sama sekali —
 * constructor ini SENGAJA tak inject-nya) — reuse `LicenseIngestPipeline`/
 * `AuthorityIngestPipeline` (core) lokal per event berurut, BUKAN
 * reimplementasi verifikasi manual, supaya konsisten dgn prinsip "semua
 * node verifikasi identik" (G4).
 */
final class LicenseBundleImporter
{
    public function __construct(
        private readonly LicenseIngestPipeline $issuerPipeline,
        private readonly AuthorityIngestPipeline $authorityPipeline,
        private readonly EntitlementCacheUpdater $cacheUpdater,
    ) {}

    public function import(LicenseBundle $bundle, int $now): Entitlement
    {
        // Governance dulu (cert-issue dkk) — CertResolver lokal butuh ini SEBELUM
        // bisa memverifikasi IssuerEvent apa pun di bundle.
        foreach ($bundle->relevantGovernanceEvents as $event) {
            $this->ingestAuthority($event);
        }
        foreach ($bundle->authorizationObjects as $event) {
            $this->ingestAuthority($event);
        }

        $events = [...$bundle->priorEvents, $bundle->event];
        usort($events, fn (IssuerEvent $a, IssuerEvent $b) => $a->sequence <=> $b->sequence);

        foreach ($events as $event) {
            $result = $this->issuerPipeline->ingest($event);
            if ($result->outcome === IngestOutcome::Invalid) {
                throw new RuntimeException("LicenseBundle import gagal: IssuerEvent {$event->eventHash()} invalid — {$result->reason}");
            }
            if ($result->outcome === IngestOutcome::Quarantined) {
                throw new RuntimeException("LicenseBundle import gagal: IssuerEvent {$event->eventHash()} quarantined (bundle tak self-contained) — {$result->reason}");
            }
        }

        LicenseBundleVaultRecord::query()->updateOrCreate(
            ['license_commitment' => $bundle->payload->commitment()],
            ['license_id' => $bundle->payload->licenseId, 'payload' => $bundle->payload->toArray()],
        );

        $payloadsByCommitment = [];
        foreach (LicenseBundleVaultRecord::query()->where('license_id', $bundle->payload->licenseId)->get() as $row) {
            $payloadsByCommitment[$row->license_commitment] = LicensePayload::fromArray($row->payload);
        }

        $record = $this->cacheUpdater->recompute($bundle->payload->licenseId, $payloadsByCommitment, $now);

        return $this->toEntitlement($record);
    }

    private function ingestAuthority(AuthorityEvent $event): void
    {
        $result = $this->authorityPipeline->ingest($event);
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("LicenseBundle import gagal: AuthorityEvent {$event->eventHash()} invalid — {$result->reason}");
        }
        if ($result->outcome === IngestOutcome::Quarantined) {
            throw new RuntimeException("LicenseBundle import gagal: AuthorityEvent {$event->eventHash()} quarantined — {$result->reason}");
        }
    }

    private function toEntitlement(EntitlementCacheRecord $record): Entitlement
    {
        return match ($record->state) {
            'active' => Entitlement::active($record->license_id, $record->product_id, $record->kind, $record->node_pubkey, $record->effective_expiry),
            'expired' => Entitlement::expired($record->license_id, $record->product_id, $record->node_pubkey, $record->effective_expiry),
            'revoked' => Entitlement::revoked($record->license_id, $record->product_id, $record->reason_code),
            'quarantined' => Entitlement::quarantined($record->license_id, $record->product_id),
            default => Entitlement::absent(),
        };
    }
}
