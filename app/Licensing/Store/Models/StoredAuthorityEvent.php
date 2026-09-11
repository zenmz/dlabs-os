<?php

namespace App\Licensing\Store\Models;

use App\Licensing\Governance\AuthorityEvent;
use Illuminate\Database\Eloquent\Model;

/** Baris = satu `AuthorityEvent` (App\Licensing\Governance\AuthorityEvent) — forest governance, paralel StoredIssuerEvent. */
class StoredAuthorityEvent extends Model
{
    public const string STATUS_VALID = 'valid';

    public const string STATUS_QUARANTINED = 'quarantined';

    protected $table = 'license_authority_events';

    protected $primaryKey = 'event_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'event_hash', 'schema_version', 'network_id', 'event_id', 'action',
        'authority_id', 'authority_pubkey', 'authority_sequence', 'prev_authority_hash',
        'payload', 'root_epoch', 'signature', 'root_signatures', 'status', 'missing_refs',
    ];

    protected function casts(): array
    {
        return [
            'payload' => 'array',
            'root_signatures' => 'array',
            'missing_refs' => 'array',
        ];
    }

    public function toAuthorityEvent(): AuthorityEvent
    {
        return new AuthorityEvent(
            networkId: $this->network_id,
            eventId: $this->event_id,
            action: $this->action,
            authorityId: $this->authority_id,
            authorityPubkey: $this->authority_pubkey,
            authoritySequence: $this->authority_sequence,
            prevAuthorityHash: $this->prev_authority_hash,
            payload: $this->payload ?? [],
            rootEpoch: $this->root_epoch,
            signature: $this->signature,
            rootSignatures: $this->root_signatures,
            schemaVersion: $this->schema_version,
        );
    }

    public static function fromAuthorityEvent(AuthorityEvent $event, string $status, ?array $missingRefs = null): self
    {
        return new self([
            'event_hash' => $event->eventHash(),
            'schema_version' => $event->schemaVersion,
            'network_id' => $event->networkId,
            'event_id' => $event->eventId,
            'action' => $event->action,
            'authority_id' => $event->authorityId,
            'authority_pubkey' => $event->authorityPubkey,
            'authority_sequence' => $event->authoritySequence,
            'prev_authority_hash' => $event->prevAuthorityHash,
            'payload' => $event->payload,
            'root_epoch' => $event->rootEpoch,
            'signature' => $event->signature,
            'root_signatures' => $event->rootSignatures,
            'status' => $status,
            'missing_refs' => $missingRefs,
        ]);
    }
}
