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
 * Ingests the LicenseChain forest (IssuerEvent): network/schema check, cert resolve (quarantine if missing),
 * signature, authorization, chain continuity, quota, persist. Fork detection never changes status here.
 */
final class LicenseIngestPipeline
{
    public function __construct(private readonly CertResolver $certResolver) {}

    public function ingest(IssuerEvent $event): IngestResult
    {
        if ($event->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('Unknown network_id');
        }
        if ($event->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('Unknown schema_version');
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
            return IngestResult::invalid('Event issuer_pubkey does not match the cert holder_pubkey.');
        }

        if (! ChainVerifier::verifyIssuerEventSignature($event, $event->issuerPubkey)) {
            return IngestResult::invalid('Invalid IssuerEvent signature.');
        }

        if ($this->certResolver->isRevoked($event->issuerCertId)) {
            return IngestResult::invalid("Cert {$event->issuerCertId} is revoked and cannot issue new events.");
        }

        if (! ChainVerifier::verifyIssuerAuthorizedForAction($cert, $event->action, $event->issuedAt)) {
            return IngestResult::invalid('Cert is not authorized for this action/time (capability/validity window).');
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
            return IngestResult::invalid('Invalid issuer chain continuity (sequence/prev_hash/issue_counter).');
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
            return IngestResult::invalid('issue_counter exceeds the effective quota or the transition is invalid.');
        }

        return null;
    }

    private function quarantine(IssuerEvent $event, array $missingRefs): IngestResult
    {
        StoredIssuerEvent::fromIssuerEvent($event, StoredIssuerEvent::STATUS_QUARANTINED, $missingRefs)->save();

        return IngestResult::quarantined($event->eventHash(), implode(',', $missingRefs));
    }
}
