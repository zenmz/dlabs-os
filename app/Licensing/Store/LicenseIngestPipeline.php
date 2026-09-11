<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\License\IssuerEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Verifier\ChainVerifier;
use App\Licensing\Verifier\QuotaVerifier;

/**
 * Ingest LicenseChain forest (IssuerEvent) — 8 langkah verifikasi
 * (10-trust-chain.md §"Verifikasi reverse chain", disesuaikan storage):
 *   1-2. parse/canonical (sudah dijamin tipe IssuerEvent) + cek network/schema
 *   3.   resolve issuer cert (quarantine kalau belum ada)
 *   4.   verify signature event vs issuer_pubkey
 *   5.   verify cert authorized utk action ini (capability/revoked/validity)
 *   6.   resolve parent, cek sequence/prev/counter continuity
 *   7.   resolve authorization refs & quota (kalau action=issue & cert reseller)
 *   8.   persist valid/quarantined
 * Fork detection TIDAK mengubah status di sini — event ttp status=valid,
 * dilaporkan on-demand lewat LicenseStore/ForkDetector (kontrak sama feed()
 * kernel: kernel/plugin tak pernah pilih cabang, cuma catat evidence).
 */
final class LicenseIngestPipeline
{
    public function __construct(private readonly CertResolver $certResolver) {}

    public function ingest(IssuerEvent $event): IngestResult
    {
        if ($event->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('network_id tidak dikenal');
        }
        if ($event->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('schema_version tidak dikenal');
        }

        $eventHash = $event->eventHash();

        if (StoredIssuerEvent::query()->whereKey($eventHash)->exists()) {
            return IngestResult::duplicate($eventHash);
        }

        $cert = $this->certResolver->resolve($event->issuerCertId);
        if ($cert === null) {
            return $this->quarantine($event, ['cert:'.$event->issuerCertId]);
        }

        if ($this->certResolver->holderPubkey($cert) !== $event->issuerPubkey) {
            return IngestResult::invalid('issuer_pubkey event tidak cocok holder_pubkey cert.');
        }

        if (! ChainVerifier::verifyIssuerEventSignature($event, $event->issuerPubkey)) {
            return IngestResult::invalid('Signature IssuerEvent tidak valid.');
        }

        if ($this->certResolver->isRevoked($event->issuerCertId)) {
            return IngestResult::invalid("Cert {$event->issuerCertId} sudah revoked — tak boleh terbitkan event baru.");
        }

        if (! ChainVerifier::verifyIssuerAuthorizedForAction($cert, $event->action, $event->issuedAt)) {
            return IngestResult::invalid('Cert tidak berwenang utk action/waktu ini (capability/validity window).');
        }

        $prevRow = null;
        if ($event->sequence > 1) {
            $prevRow = StoredIssuerEvent::query()
                ->where('issuer_pubkey', $event->issuerPubkey)
                ->where('sequence', $event->sequence - 1)
                ->where('status', StoredIssuerEvent::STATUS_VALID)
                ->first();

            if ($prevRow === null) {
                return $this->quarantine($event, ['parent:'.$event->issuerPubkey.':'.($event->sequence - 1)]);
            }
        }

        $prevEvent = $prevRow?->toIssuerEvent();
        if (! ChainVerifier::verifyIssuerChainContinuity($event, $prevEvent)) {
            return IngestResult::invalid('Kontinuitas chain issuer tidak valid (sequence/prev_hash/issue_counter).');
        }

        if ($event->action === IssuerEvent::ACTION_ISSUE && $cert instanceof ResellerCert) {
            $quotaCheck = $this->verifyQuota($event, $cert, $prevEvent?->issueCounter ?? 0);
            if ($quotaCheck !== null) {
                return $quotaCheck;
            }
        }

        StoredIssuerEvent::fromIssuerEvent($event, StoredIssuerEvent::STATUS_VALID)->save();

        return IngestResult::valid($eventHash);
    }

    private function verifyQuota(IssuerEvent $event, ResellerCert $cert, int $previousIssueCounter): ?IngestResult
    {
        $topups = [];
        foreach ($event->authorizationRefs as $ref) {
            $row = StoredAuthorityEvent::query()
                ->whereKey($ref)
                ->where('action', AuthorityEvent::ACTION_QUOTA_TOPUP)
                ->where('status', StoredAuthorityEvent::STATUS_VALID)
                ->first();

            if ($row === null) {
                return $this->quarantine($event, ['authorization_ref:'.$ref]);
            }

            $topups[] = QuotaTopup::fromArray($row->payload);
        }

        $effectiveQuota = QuotaVerifier::effectiveQuota($cert, $topups);

        if (! QuotaVerifier::isIssueCounterTransitionValid($previousIssueCounter, $event, $effectiveQuota)) {
            return IngestResult::invalid('issue_counter melebihi kuota efektif atau transisi tidak valid.');
        }

        return null;
    }

    private function quarantine(IssuerEvent $event, array $missingRefs): IngestResult
    {
        StoredIssuerEvent::fromIssuerEvent($event, StoredIssuerEvent::STATUS_QUARANTINED, $missingRefs)->save();

        return IngestResult::quarantined($event->eventHash(), implode(',', $missingRefs));
    }
}
