<?php

namespace App\Licensing\Verifier;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Cert\RootPolicy;
use App\Licensing\Cert\RootRotation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\CascadeRevoke;
use App\Licensing\License\IssuerEvent;
use App\Licensing\SignedStruct;

/** Pure, fail-closed pieces of the reverse-chain verification (signature, cert, capability, continuity); each returns false instead of throwing. */
final class ChainVerifier
{
    /** Generic root-signed cert: root_epoch matches and the threshold signature is valid. */
    public static function verifyRootSigned(RootPolicy $policyAtEpoch, SignedStruct $cert, int $certRootEpoch, array $rootSignatures): bool
    {
        if ($certRootEpoch !== $policyAtEpoch->epoch) {
            return false;
        }

        return $policyAtEpoch->verifyThresholdSignatures($rootSignatures, $cert->signingBytes());
    }

    /** Root rotation needs both the OLD and the NEW root threshold. */
    public static function verifyRootRotation(RootPolicy $oldPolicy, RootRotation $rotation): bool
    {
        if ($rotation->oldPolicyHash !== $oldPolicy->contentHash()) {
            return false;
        }

        if ($rotation->newPolicy->epoch !== $oldPolicy->epoch + 1) {
            return false;
        }

        $signingBytes = $rotation->signingBytes();

        return $oldPolicy->verifyThresholdSignatures($rotation->oldRootSignatures, $signingBytes)
            && $rotation->newPolicy->verifyThresholdSignatures($rotation->newRootSignatures, $signingBytes);
    }

    public static function verifyIssuerEventSignature(IssuerEvent $event, string $issuerPubkey): bool
    {
        if ($event->signature === null) {
            return false;
        }

        return $event->signatureValidFor($event->signature, $issuerPubkey);
    }

    /** Per-issuer continuity: sequence +1, prev_event_hash matches, issue_counter rises only on issue; null $prevEvent means genesis. */
    public static function verifyIssuerChainContinuity(IssuerEvent $event, ?IssuerEvent $prevEvent): bool
    {
        if ($prevEvent === null) {
            return $event->sequence === 1 && $event->prevEventHash === null;
        }

        if ($event->sequence !== $prevEvent->sequence + 1) {
            return false;
        }

        if ($event->prevEventHash !== $prevEvent->eventHash()) {
            return false;
        }

        return $event->action === IssuerEvent::ACTION_ISSUE
            ? $event->issueCounter === $prevEvent->issueCounter + 1
            : $event->issueCounter === $prevEvent->issueCounter;
    }

    public static function verifyAuthorityEventSignature(AuthorityEvent $event, ?RootPolicy $rootPolicyAtEpoch, ?string $authorityPubkey): bool
    {
        if ($event->isRootAuthored()) {
            if ($rootPolicyAtEpoch === null || $event->rootSignatures === null) {
                return false;
            }
            if ($rootPolicyAtEpoch->epoch !== $event->rootEpoch) {
                return false;
            }

            return $rootPolicyAtEpoch->verifyThresholdSignatures($event->rootSignatures, $event->signingBytes());
        }

        if ($authorityPubkey === null || $event->signature === null) {
            return false;
        }

        return $event->signatureValidFor($event->signature, $authorityPubkey);
    }

    public static function verifyAuthorityChainContinuity(AuthorityEvent $event, ?AuthorityEvent $prevEvent): bool
    {
        if ($prevEvent === null) {
            return $event->authoritySequence === 1 && $event->prevAuthorityHash === null;
        }

        return $event->authoritySequence === $prevEvent->authoritySequence + 1
            && $event->prevAuthorityHash === $prevEvent->eventHash();
    }

    /** Cutoff is checked against `last_valid_issuer_sequence`, not `issued_at`, so backdating cannot bypass it. */
    public static function verifyEventNotAfterRevokeCutoff(IssuerEvent $event, ?int $lastValidIssuerSequence): bool
    {
        return $lastValidIssuerSequence === null || $event->sequence <= $lastValidIssuerSequence;
    }

    /** Cert must be valid at $timestamp and (operational) hold the capability for the action; reseller never gets `license.revoke.any`. */
    public static function verifyIssuerAuthorizedForAction(
        OperationalSignerCert|ResellerCert $cert,
        string $action,
        int $timestamp,
        bool $revokingOwnIssuance = true,
    ): bool {
        if (! $cert->isValidAt($timestamp)) {
            return false;
        }

        if ($cert instanceof ResellerCert) {
            if ($action === IssuerEvent::ACTION_REVOKE) {
                return $revokingOwnIssuance;
            }

            return true;
        }

        $requiredCapability = match ($action) {
            IssuerEvent::ACTION_ISSUE => Capability::LicenseIssue,
            IssuerEvent::ACTION_RENEW => Capability::LicenseRenew,
            IssuerEvent::ACTION_MIGRATE => Capability::LicenseMigrate,
            IssuerEvent::ACTION_REVOKE => $revokingOwnIssuance ? Capability::LicenseRevoke : Capability::LicenseRevokeAny,
            default => null,
        };

        return $requiredCapability !== null && $cert->hasCapability($requiredCapability);
    }

    /** Cascade `all` is valid only via direct root threshold signature, never via cert capability. */
    public static function verifyCascadeAuthorization(
        CascadeRevoke $cascade,
        AuthorityEvent $authorityEvent,
        ?RootPolicy $rootPolicyAtEpoch,
        ?OperationalSignerCert $operationalCert,
        int $timestamp,
    ): bool {
        if ($cascade->mode === CascadeRevoke::MODE_ALL) {
            if ($rootPolicyAtEpoch === null) {
                return false;
            }

            return self::verifyAuthorityEventSignature($authorityEvent, $rootPolicyAtEpoch, null)
                && $authorityEvent->isRootAuthored();
        }

        if ($operationalCert === null || ! $operationalCert->isValidAt($timestamp)) {
            return false;
        }

        return $operationalCert->hasCapability(Capability::ResellerRevokeCascade);
    }
}
