<?php

namespace App\Licensing\Store;

use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\IssuerEvent;

/** Wire envelope sent through `feed()`: `{kind: "issuer-event"|"authority-event", data: {...}}`; `kind` discriminates the two event types sharing one feed_id. */
final class WireCodec
{
    public const string KIND_ISSUER_EVENT = 'issuer-event';

    public const string KIND_AUTHORITY_EVENT = 'authority-event';

    public static function encodeIssuerEvent(IssuerEvent $event): array
    {
        return [
            'kind' => self::KIND_ISSUER_EVENT,
            'data' => [...$event->payload(), 'signature' => $event->signature],
        ];
    }

    public static function encodeAuthorityEvent(AuthorityEvent $event): array
    {
        return [
            'kind' => self::KIND_AUTHORITY_EVENT,
            'data' => [...$event->payload(), 'signature' => $event->signature, 'root_signatures' => $event->rootSignatures],
        ];
    }

    public static function decodeEnvelope(array $frame): IssuerEvent|AuthorityEvent|null
    {
        $data = $frame['data'] ?? null;
        if (! is_array($data)) {
            return null;
        }

        return match ($frame['kind'] ?? null) {
            self::KIND_ISSUER_EVENT => self::decodeIssuerEvent($data),
            self::KIND_AUTHORITY_EVENT => self::decodeAuthorityEvent($data),
            default => null,
        };
    }

    public static function decodeIssuerEvent(array $data): IssuerEvent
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
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }

    public static function decodeAuthorityEvent(array $data): AuthorityEvent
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
            signature: $data['signature'],
            rootSignatures: $data['root_signatures'],
            schemaVersion: $data['schema_version'],
        );
    }
}
