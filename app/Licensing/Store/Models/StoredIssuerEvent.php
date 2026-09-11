<?php

namespace App\Licensing\Store\Models;

use App\Licensing\License\IssuerEvent;
use Illuminate\Database\Eloquent\Model;

/**
 * Baris = satu `IssuerEvent` (App\Licensing\License\IssuerEvent) tervalidasi
 * atau quarantined. Content-addressed (`event_hash` = primary key) —
 * append-only, TIDAK ADA method update/delete domain di model ini.
 */
class StoredIssuerEvent extends Model
{
    public const string STATUS_VALID = 'valid';

    public const string STATUS_QUARANTINED = 'quarantined';

    protected $table = 'license_issuer_events';

    protected $primaryKey = 'event_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'event_hash', 'schema_version', 'network_id', 'event_id',
        'issuer_pubkey', 'issuer_cert_id', 'sequence', 'prev_event_hash',
        'issue_counter', 'action', 'license_commitment', 'replaces_commitment',
        'issued_at', 'authorization_refs', 'signature', 'status', 'missing_refs',
    ];

    protected function casts(): array
    {
        return [
            'authorization_refs' => 'array',
            'missing_refs' => 'array',
        ];
    }

    public function toIssuerEvent(): IssuerEvent
    {
        return new IssuerEvent(
            networkId: $this->network_id,
            eventId: $this->event_id,
            issuerPubkey: $this->issuer_pubkey,
            issuerCertId: $this->issuer_cert_id,
            sequence: $this->sequence,
            prevEventHash: $this->prev_event_hash,
            issueCounter: $this->issue_counter,
            action: $this->action,
            licenseCommitment: $this->license_commitment,
            replacesCommitment: $this->replaces_commitment,
            issuedAt: $this->issued_at,
            authorizationRefs: $this->authorization_refs ?? [],
            signature: $this->signature,
            schemaVersion: $this->schema_version,
        );
    }

    public static function fromIssuerEvent(IssuerEvent $event, string $status, ?array $missingRefs = null): self
    {
        return new self([
            'event_hash' => $event->eventHash(),
            'schema_version' => $event->schemaVersion,
            'network_id' => $event->networkId,
            'event_id' => $event->eventId,
            'issuer_pubkey' => $event->issuerPubkey,
            'issuer_cert_id' => $event->issuerCertId,
            'sequence' => $event->sequence,
            'prev_event_hash' => $event->prevEventHash,
            'issue_counter' => $event->issueCounter,
            'action' => $event->action,
            'license_commitment' => $event->licenseCommitment,
            'replaces_commitment' => $event->replacesCommitment,
            'issued_at' => $event->issuedAt,
            'authorization_refs' => $event->authorizationRefs,
            'signature' => $event->signature,
            'status' => $status,
            'missing_refs' => $missingRefs,
        ]);
    }
}
