<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use Illuminate\Support\Str;

/**
 * Pure builder generik utk AuthorityEvent signer-authored — dipakai
 * `GovernanceIssuanceService` (topup/cascade-revoke non-`all`) DAN nantinya
 * `DMarketAdmin` (cert-issue/cert-revoke) tanpa duplikasi logic
 * sequence/prev_authority_hash. Operasi ROOT-authored dibangun langsung
 * oleh `RootCeremonyDraft` (authority_pubkey=null, bukan lewat sini).
 */
final class AuthorityEventBuilder
{
    /** $now sengaja diterima (konsistensi API dgn builder lain) meski AuthorityEvent tak simpan issuedAt sendiri — issued_at ada di dalam $payload domain (mis. QuotaTopup::issuedAt). */
    public static function buildSignerAuthored(
        string $authorityId,
        string $authorityPubkey,
        ?StoredAuthorityEvent $tip,
        string $action,
        array $payload,
        int $rootEpoch,
        int $now,
    ): AuthorityEvent {
        return new AuthorityEvent(
            networkId: DomainSeparation::NETWORK_ID,
            eventId: (string) Str::uuid(),
            action: $action,
            authorityId: $authorityId,
            authorityPubkey: $authorityPubkey,
            authoritySequence: ($tip?->authority_sequence ?? 0) + 1,
            prevAuthorityHash: $tip?->event_hash,
            payload: $payload,
            rootEpoch: $rootEpoch,
            signature: null,
            rootSignatures: null,
        );
    }

    public static function tipFor(string $authorityId): ?StoredAuthorityEvent
    {
        return StoredAuthorityEvent::query()
            ->where('authority_id', $authorityId)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->orderByDesc('authority_sequence')
            ->first();
    }

    public static function withSignature(AuthorityEvent $event, string $signature): AuthorityEvent
    {
        return new AuthorityEvent(
            networkId: $event->networkId,
            eventId: $event->eventId,
            action: $event->action,
            authorityId: $event->authorityId,
            authorityPubkey: $event->authorityPubkey,
            authoritySequence: $event->authoritySequence,
            prevAuthorityHash: $event->prevAuthorityHash,
            payload: $event->payload,
            rootEpoch: $event->rootEpoch,
            signature: $signature,
            rootSignatures: $event->rootSignatures,
            schemaVersion: $event->schemaVersion,
        );
    }

    /** @param array<int, array{key_id: string, signature: string}> $rootSignatures */
    public static function withRootSignatures(AuthorityEvent $event, array $rootSignatures): AuthorityEvent
    {
        return new AuthorityEvent(
            networkId: $event->networkId,
            eventId: $event->eventId,
            action: $event->action,
            authorityId: $event->authorityId,
            authorityPubkey: $event->authorityPubkey,
            authoritySequence: $event->authoritySequence,
            prevAuthorityHash: $event->prevAuthorityHash,
            payload: $event->payload,
            rootEpoch: $event->rootEpoch,
            signature: $event->signature,
            rootSignatures: $rootSignatures,
            schemaVersion: $event->schemaVersion,
        );
    }

    /** Rekonstruksi AuthorityEvent unsigned dari array `event->payload()` yang disimpan di journal. */
    public static function fromUnsignedPayload(array $data): AuthorityEvent
    {
        return new AuthorityEvent(
            networkId: $data['network_id'],
            eventId: $data['event_id'],
            action: $data['action'],
            authorityId: $data['authority_id'],
            authorityPubkey: $data['authority_pubkey'],
            authoritySequence: $data['authority_sequence'],
            prevAuthorityHash: $data['prev_authority_hash'],
            payload: $data['payload'],
            rootEpoch: $data['root_epoch'],
            signature: null,
            rootSignatures: null,
            schemaVersion: $data['schema_version'],
        );
    }
}
