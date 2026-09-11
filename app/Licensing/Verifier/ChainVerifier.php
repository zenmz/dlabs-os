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

/**
 * Bagian-bagian pure dari algoritma reverse-chain 7-langkah
 * (10-trust-chain.md): "canonicalize+verify sig -> resolve cert -> verify
 * root threshold vs epoch -> cek validity/capability/scope -> cek chain
 * continuity -> fork check -> materialize". Fork check ada di
 * ForkDetector, materialize (fold) ada di License\LicenseFold — kelas ini
 * mengisi langkah signature/cert/capability/continuity di antaranya.
 *
 * Setiap method independen & fail-closed (kembalikan false, TIDAK throw,
 * kecuali argumen jelas salah tipe) — supaya orkestrasi lengkap (nanti,
 * saat integrasi feed()/daemon) tinggal AND semua langkah yang relevan.
 */
final class ChainVerifier
{
    /** Sertifikat root-signed generik: verifikasi root_epoch cocok + threshold signature valid. */
    public static function verifyRootSigned(RootPolicy $policyAtEpoch, SignedStruct $cert, int $certRootEpoch, array $rootSignatures): bool
    {
        if ($certRootEpoch !== $policyAtEpoch->epoch) {
            return false;
        }

        return $policyAtEpoch->verifyThresholdSignatures($rootSignatures, $cert->signingBytes());
    }

    /** Rotasi root WAJIB dual-threshold: root LAMA dan root BARU sama-sama menandatangani. */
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

    /**
     * Kontinuitas chain per-issuer: sequence naik 1, prev_event_hash cocok
     * hash event sebelumnya, issue_counter naik HANYA saat action=issue.
     * $prevEvent = null berarti $event diklaim genesis (sequence=1).
     */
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

    /**
     * `cert-revoke` WAJIB membawa `last_valid_issuer_sequence` — event
     * issuer dgn sequence di atas cutoff itu ditolak MESKI timestamp
     * dipalsu jadi tampak lama (backdated). Cutoff dicek terhadap
     * SEQUENCE, bukan `issued_at`, supaya tak bisa dilewati cuma dgn
     * memundurkan jam (15-threat-model.md).
     */
    public static function verifyEventNotAfterRevokeCutoff(IssuerEvent $event, ?int $lastValidIssuerSequence): bool
    {
        return $lastValidIssuerSequence === null || $event->sequence <= $lastValidIssuerSequence;
    }

    /**
     * Cert dianggap sah menerbitkan $event pada $timestamp bila: valid
     * pada rentang waktu itu, dan (untuk OperationalSignerCert) punya
     * capability yang sesuai action. ResellerCert tidak mengenal capability
     * generik — hak issue/renew/migrate/revoke MILIK-SENDIRI melekat pada
     * keberadaan cert itu sendiri, tapi `license.revoke.any` (revoke
     * lisensi issuer LAIN) TIDAK PERNAH sah untuk reseller.
     */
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

    /**
     * Cascade `all` HANYA sah lewat threshold root signature LANGSUNG pada
     * AuthorityEvent-nya sendiri — TIDAK PERNAH lewat delegasi capability
     * cert apa pun (05-design-invariants.md; Capability tak punya string
     * untuk mode ini secara sengaja).
     */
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
