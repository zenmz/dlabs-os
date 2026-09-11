<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\LicenseBundle;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;
use RuntimeException;

/**
 * Kumpulkan chain `IssuerEvent`+`LicensePayload` milik satu `license_id`
 * (dari `license_commitment` yang privat-nya kita punya di
 * `license_bundle_vault`) + cert-issue AuthorityEvent milik issuer cert +
 * authorization_refs + governance revoke/cascade yang relevan -> bungkus
 * `LicenseBundle` (core) — SELF-CONTAINED supaya bisa diverifikasi
 * `LicenseBundleImporter` 100% offline di store lain (G4).
 */
final class LicenseBundleAssembler
{
    public function __construct(private readonly CertResolver $certResolver) {}

    /** @param array<string, LicensePayload> $payloadsByCommitment keyed by LicensePayload::commitment() */
    public function assemble(string $licenseId, array $payloadsByCommitment): LicenseBundle
    {
        $rows = StoredIssuerEvent::query()
            ->where('status', StoredIssuerEvent::STATUS_VALID)
            ->get()
            ->filter(fn (StoredIssuerEvent $r) => isset($payloadsByCommitment[$r->license_commitment]))
            ->sortBy('sequence')
            ->values();

        if ($rows->isEmpty()) {
            throw new RuntimeException("Tak ada IssuerEvent lokal utk license_id {$licenseId} (payloadsByCommitment kosong/tak cocok).");
        }

        $tipRow = $rows->last();
        $tipEvent = $tipRow->toIssuerEvent();
        $tipPayload = $payloadsByCommitment[$tipRow->license_commitment];

        $priorEvents = $rows->slice(0, -1)->map(fn (StoredIssuerEvent $r) => $r->toIssuerEvent())->values()->all();

        $cert = $this->certResolver->resolve($tipEvent->issuerCertId);
        $certChain = $cert !== null ? [$cert] : [];

        $authorizationObjects = [];
        foreach ($tipEvent->authorizationRefs as $ref) {
            $row = StoredAuthorityEvent::query()->find($ref);
            if ($row !== null) {
                $authorizationObjects[] = $row->toAuthorityEvent();
            }
        }

        $relevantGovernanceEvents = [];

        // cert-issue milik issuer_cert_id ini WAJIB ikut — LicenseBundleImporter di store
        // lain butuh ini utk CertResolver bisa resolve cert sebelum ingest IssuerEvent.
        $certIssueRow = StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_ISSUE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->first(fn (StoredAuthorityEvent $r) => ($r->payload['cert']['cert_id'] ?? null) === $tipEvent->issuerCertId);
        if ($certIssueRow !== null) {
            $relevantGovernanceEvents[] = $certIssueRow->toAuthorityEvent();
        }

        $revokeAndCascadeRows = StoredAuthorityEvent::query()
            ->whereIn('action', [AuthorityEvent::ACTION_CERT_REVOKE, AuthorityEvent::ACTION_CASCADE_REVOKE])
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->filter(fn (StoredAuthorityEvent $r) => ($r->payload['cert_id'] ?? $r->payload['reseller_cert_id'] ?? null) === $tipEvent->issuerCertId);
        foreach ($revokeAndCascadeRows as $row) {
            $relevantGovernanceEvents[] = $row->toAuthorityEvent();
        }

        return new LicenseBundle(
            event: $tipEvent,
            payload: $tipPayload,
            issuerCertChain: $certChain,
            authorizationObjects: $authorizationObjects,
            relevantGovernanceEvents: $relevantGovernanceEvents,
            priorEvents: $priorEvents,
        );
    }
}
