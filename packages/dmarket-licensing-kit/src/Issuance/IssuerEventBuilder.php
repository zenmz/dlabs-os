<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\DomainSeparation;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\Models\StoredIssuerEvent;
use Illuminate\Support\Str;
use InvalidArgumentException;

/**
 * Pure builder — hasilkan `IssuerEvent`+`LicensePayload` UNSIGNED
 * (signature=null) sesuai aturan 30-license-lifecycle.md. Tidak menyentuh
 * jaringan/DB tulis (kecuali baca `$tip` yang sudah diresolve pemanggil).
 */
final class IssuerEventBuilder
{
    private const int RENEW_MAX_HORIZON_DAYS = 400;

    /** @return array{event: IssuerEvent, payload: LicensePayload} */
    public static function buildIssue(
        ?StoredIssuerEvent $tip,
        string $issuerPubkey,
        string $issuerCertId,
        string $productId,
        string $kind,
        ?string $nodePubkey,
        ?int $effectiveExpiry,
        string $termsHash,
        ?string $orderRefHash,
        array $authorizationRefs,
        int $now,
    ): array {
        $payload = new LicensePayload(
            networkId: DomainSeparation::NETWORK_ID,
            payloadType: LicensePayload::TYPE_ISSUE,
            commitmentSalt: bin2hex(random_bytes(16)),
            licenseId: (string) Str::uuid(),
            productId: $productId,
            kind: $kind,
            nodePubkey: $nodePubkey,
            issuedAt: $now,
            effectiveExpiry: $effectiveExpiry,
            termsHash: $termsHash,
            replacesCommitment: null,
            orderRefHash: $orderRefHash,
            reasonCode: null,
        );

        $event = new IssuerEvent(
            networkId: DomainSeparation::NETWORK_ID,
            eventId: (string) Str::uuid(),
            issuerPubkey: $issuerPubkey,
            issuerCertId: $issuerCertId,
            sequence: ($tip?->sequence ?? 0) + 1,
            prevEventHash: $tip?->event_hash,
            issueCounter: ($tip?->issue_counter ?? 0) + 1,
            action: IssuerEvent::ACTION_ISSUE,
            licenseCommitment: $payload->commitment(),
            replacesCommitment: null,
            issuedAt: $now,
            authorizationRefs: $authorizationRefs,
        );

        return ['event' => $event, 'payload' => $payload];
    }

    /** @return array{event: IssuerEvent, payload: LicensePayload} */
    public static function buildRenew(
        StoredIssuerEvent $tip,
        LicensePayload $currentPayload,
        int $additionalTermSeconds,
        int $now,
    ): array {
        if ($currentPayload->kind !== LicensePayload::KIND_SUBSCRIPTION) {
            throw new InvalidArgumentException('Renew hanya berlaku utk LicensePayload kind=subscription.');
        }

        $baseExpiry = max($currentPayload->effectiveExpiry ?? $now, $now);
        $newExpiry = $baseExpiry + $additionalTermSeconds;
        $maxHorizon = $now + self::RENEW_MAX_HORIZON_DAYS * 86400;

        if ($newExpiry > $maxHorizon) {
            throw new InvalidArgumentException(sprintf(
                'Renew melebihi horizon maksimum %d hari dari sekarang (effective_expiry hasil %d > batas %d).',
                self::RENEW_MAX_HORIZON_DAYS, $newExpiry, $maxHorizon,
            ));
        }

        $payload = new LicensePayload(
            networkId: DomainSeparation::NETWORK_ID,
            payloadType: LicensePayload::TYPE_RENEW,
            commitmentSalt: bin2hex(random_bytes(16)),
            licenseId: $currentPayload->licenseId,
            productId: $currentPayload->productId,
            kind: $currentPayload->kind,
            nodePubkey: $currentPayload->nodePubkey,
            issuedAt: $now,
            effectiveExpiry: $newExpiry,
            termsHash: $currentPayload->termsHash,
            replacesCommitment: $currentPayload->commitment(),
            orderRefHash: null,
            reasonCode: null,
        );

        $event = self::successorEvent($tip, IssuerEvent::ACTION_RENEW, $payload, $now, keepIssueCounter: true);

        return ['event' => $event, 'payload' => $payload];
    }

    /** @return array{event: IssuerEvent, payload: LicensePayload} */
    public static function buildRevoke(
        StoredIssuerEvent $tip,
        LicensePayload $currentPayload,
        string $reasonCode,
        int $now,
    ): array {
        $payload = new LicensePayload(
            networkId: DomainSeparation::NETWORK_ID,
            payloadType: LicensePayload::TYPE_REVOKE,
            commitmentSalt: bin2hex(random_bytes(16)),
            licenseId: $currentPayload->licenseId,
            productId: $currentPayload->productId,
            kind: $currentPayload->kind,
            nodePubkey: $currentPayload->nodePubkey,
            issuedAt: $now,
            effectiveExpiry: $currentPayload->effectiveExpiry,
            termsHash: $currentPayload->termsHash,
            replacesCommitment: $currentPayload->commitment(),
            orderRefHash: null,
            reasonCode: $reasonCode,
        );

        $event = self::successorEvent($tip, IssuerEvent::ACTION_REVOKE, $payload, $now, keepIssueCounter: true);

        return ['event' => $event, 'payload' => $payload];
    }

    /** @return array{event: IssuerEvent, payload: LicensePayload} */
    public static function buildMigrate(
        StoredIssuerEvent $tip,
        LicensePayload $currentPayload,
        string $newNodePubkey,
        string $reasonCode,
        int $now,
    ): array {
        $payload = new LicensePayload(
            networkId: DomainSeparation::NETWORK_ID,
            payloadType: LicensePayload::TYPE_MIGRATE,
            commitmentSalt: bin2hex(random_bytes(16)),
            licenseId: $currentPayload->licenseId,
            productId: $currentPayload->productId,
            kind: $currentPayload->kind,
            nodePubkey: $newNodePubkey,
            issuedAt: $now,
            effectiveExpiry: $currentPayload->effectiveExpiry,
            termsHash: $currentPayload->termsHash,
            replacesCommitment: $currentPayload->commitment(),
            orderRefHash: null,
            reasonCode: $reasonCode,
        );

        $event = self::successorEvent($tip, IssuerEvent::ACTION_MIGRATE, $payload, $now, keepIssueCounter: true);

        return ['event' => $event, 'payload' => $payload];
    }

    private static function successorEvent(StoredIssuerEvent $tip, string $action, LicensePayload $payload, int $now, bool $keepIssueCounter): IssuerEvent
    {
        return new IssuerEvent(
            networkId: DomainSeparation::NETWORK_ID,
            eventId: (string) Str::uuid(),
            issuerPubkey: $tip->issuer_pubkey,
            issuerCertId: $tip->issuer_cert_id,
            sequence: $tip->sequence + 1,
            prevEventHash: $tip->event_hash,
            issueCounter: $keepIssueCounter ? $tip->issue_counter : $tip->issue_counter + 1,
            action: $action,
            licenseCommitment: $payload->commitment(),
            replacesCommitment: $payload->replacesCommitment,
            issuedAt: $now,
            authorizationRefs: [],
        );
    }

    /** Rekonstruksi IssuerEvent unsigned dari array `event->payload()` yang disimpan di journal — replay identik, TANPA rebuild dari tip. */
    public static function fromUnsignedPayload(array $data): IssuerEvent
    {
        return new IssuerEvent(
            networkId: $data['network_id'],
            eventId: $data['event_id'],
            issuerPubkey: $data['issuer_pubkey'],
            issuerCertId: $data['issuer_cert_id'],
            sequence: $data['sequence'],
            prevEventHash: $data['prev_event_hash'],
            issueCounter: $data['issue_counter'],
            action: $data['action'],
            licenseCommitment: $data['license_commitment'],
            replacesCommitment: $data['replaces_commitment'],
            issuedAt: $data['issued_at'],
            authorizationRefs: $data['authorization_refs'],
            schemaVersion: $data['schema_version'],
        );
    }
}
