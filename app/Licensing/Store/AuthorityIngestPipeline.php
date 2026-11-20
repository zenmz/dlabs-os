<?php

namespace App\Licensing\Store;

use App\Events\AuthorityEventStored;
use App\Events\CertRevoked;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Verifier\ChainVerifier;

/** Ingests the governance forest (AuthorityEvent); parallels LicenseIngestPipeline for root- and signer-authored events. */
final class AuthorityIngestPipeline
{
    private const array CAPABILITY_BY_ACTION = [
        AuthorityEvent::ACTION_CERT_ISSUE => Capability::ResellerIssue,
        AuthorityEvent::ACTION_CERT_REVOKE => Capability::ResellerRevoke,
        AuthorityEvent::ACTION_QUOTA_TOPUP => Capability::ResellerTopup,
        AuthorityEvent::ACTION_QUOTA_ADJUSTMENT => Capability::ResellerTopup,
        AuthorityEvent::ACTION_CASCADE_REVOKE => Capability::ResellerRevokeCascade,
    ];

    public function __construct(
        private readonly RootPolicyResolver $rootPolicies,
        private readonly CertResolver $certResolver,
    ) {}

    public function ingest(AuthorityEvent $event): IngestResult
    {
        if ($event->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('Unknown network_id');
        }
        if ($event->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('Unknown schema_version');
        }

        $eventHash = $event->eventHash();

        if (StoredAuthorityEvent::query()->whereKey($eventHash)->exists()) {
            return IngestResult::duplicate($eventHash);
        }

        if ($event->isRootAuthored()) {
            $signatureCheck = $this->verifyRootAuthored($event);
            if ($signatureCheck !== null) {
                return $signatureCheck;
            }
        } else {
            $signatureCheck = $this->verifySignerAuthored($event);
            if ($signatureCheck instanceof IngestResult) {
                return $signatureCheck;
            }
        }

        // Per-authority_id chain continuity.
        if ($event->isGenesis()) {
            // A genesis at root:epoch{N>1} requires a valid root-rotate that opened that epoch.
            if ($event->isRootAuthored() && $this->rootEpochOf($event->authorityId) > 1) {
                $opened = StoredAuthorityEvent::query()
                    ->where('action', AuthorityEvent::ACTION_ROOT_ROTATE)
                    ->where('status', StoredAuthorityEvent::STATUS_VALID)
                    ->get()
                    ->contains(fn (StoredAuthorityEvent $r) => ($r->payload['new_policy']['epoch'] ?? null) === $this->rootEpochOf($event->authorityId));

                if (! $opened) {
                    return IngestResult::invalid("root:epoch{$this->rootEpochOf($event->authorityId)} has not been opened by a root-rotate; two active epochs without a link are rejected.");
                }
            }
        } else {
            $prevRow = StoredAuthorityEvent::query()
                ->where('authority_id', $event->authorityId)
                ->where('authority_sequence', $event->authoritySequence - 1)
                ->where('status', StoredAuthorityEvent::STATUS_VALID)
                ->first();

            if ($prevRow === null) {
                return $this->quarantine($event, ['parent:'.$event->authorityId.':'.($event->authoritySequence - 1)]);
            }

            if (! ChainVerifier::verifyAuthorityChainContinuity($event, $prevRow->toAuthorityEvent())) {
                return IngestResult::invalid('Invalid authority chain continuity (sequence/prev_hash/hash mismatch).');
            }
        }

        StoredAuthorityEvent::fromAuthorityEvent($event, StoredAuthorityEvent::STATUS_VALID)->save();

        // Emitted here because every cert-revoke path (feed, catch-up, local ceremony, quarantine promotion) passes through this point.
        if ($event->action === AuthorityEvent::ACTION_CERT_REVOKE) {
            $certId = $event->payload['cert_id'] ?? null;
            if (is_string($certId)) {
                CertRevoked::dispatch($certId);
            }
        }

        // A newly arrived cert can unlock artifacts waiting on it in other layers.
        AuthorityEventStored::dispatch($eventHash, $event->action);

        return IngestResult::valid($eventHash);
    }

    private function verifyRootAuthored(AuthorityEvent $event): ?IngestResult
    {
        $policy = $this->rootPolicies->forEpoch($event->rootEpoch);
        if ($policy === null) {
            return IngestResult::invalid("Unknown RootPolicy epoch {$event->rootEpoch}.");
        }

        if (! ChainVerifier::verifyAuthorityEventSignature($event, $policy, null)) {
            return IngestResult::invalid('Invalid root threshold signature for this AuthorityEvent.');
        }

        return null;
    }

    /** @return IngestResult|null null means it passed */
    private function verifySignerAuthored(AuthorityEvent $event): ?IngestResult
    {
        $cert = $this->certResolver->resolve($event->authorityId);
        if ($cert === null) {
            return $this->quarantine($event, ['cert:'.$event->authorityId]);
        }

        if (! $cert instanceof OperationalSignerCert) {
            return IngestResult::invalid('A signer-authored governance event is only valid from an OperationalSignerCert.');
        }

        if (! ChainVerifier::verifyAuthorityEventSignature($event, null, $cert->holderPubkey)) {
            return IngestResult::invalid('Invalid signer signature for this AuthorityEvent.');
        }

        $requiredCapability = self::CAPABILITY_BY_ACTION[$event->action] ?? null;
        if ($requiredCapability !== null && ! $cert->hasCapability($requiredCapability)) {
            return IngestResult::invalid("Cert {$event->authorityId} lacks capability {$requiredCapability->value}.");
        }

        return null;
    }

    private function rootEpochOf(string $authorityId): int
    {
        return (int) str_replace('root:epoch', '', $authorityId);
    }

    private function quarantine(AuthorityEvent $event, array $missingRefs): IngestResult
    {
        StoredAuthorityEvent::fromAuthorityEvent($event, StoredAuthorityEvent::STATUS_QUARANTINED, $missingRefs)->save();

        return IngestResult::quarantined($event->eventHash(), implode(',', $missingRefs));
    }
}
