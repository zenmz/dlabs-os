<?php

namespace App\Licensing\Governance;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;
use InvalidArgumentException;

/** Per-authority governance forest, parallel to IssuerEvent; exactly one of $rootSignatures (root:epoch{N}) or $signature + $authorityPubkey must be set. */
final readonly class AuthorityEvent extends SignedStruct
{
    public const string ACTION_CERT_ISSUE = 'cert-issue';

    public const string ACTION_CERT_REVOKE = 'cert-revoke';

    public const string ACTION_QUOTA_TOPUP = 'quota-topup';

    public const string ACTION_QUOTA_ADJUSTMENT = 'quota-adjustment';

    public const string ACTION_CASCADE_REVOKE = 'cascade-revoke';

    public const string ACTION_ROOT_ROTATE = 'root-rotate';

    private const array ACTIONS = [
        self::ACTION_CERT_ISSUE,
        self::ACTION_CERT_REVOKE,
        self::ACTION_QUOTA_TOPUP,
        self::ACTION_QUOTA_ADJUSTMENT,
        self::ACTION_CASCADE_REVOKE,
        self::ACTION_ROOT_ROTATE,
    ];

    /**
     * @param  array<string, mixed>  $payload  action-specific payload (e.g. QuotaTopup::toArray())
     * @param  array<int, array{key_id: string, signature: string}>|null  $rootSignatures
     */
    public function __construct(
        public string $networkId,
        public string $eventId,
        public string $action,
        public string $authorityId,
        public ?string $authorityPubkey,
        public int $authoritySequence,
        public ?string $prevAuthorityHash,
        public array $payload,
        public int $rootEpoch,
        public ?string $signature,
        public ?array $rootSignatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {
        if (! in_array($action, self::ACTIONS, true)) {
            throw new InvalidArgumentException("AuthorityEvent action unknown: {$action}");
        }

        if ($this->authoritySequence === 1 && $this->prevAuthorityHash !== null) {
            throw new InvalidArgumentException('Genesis event (sequence=1) must not have prev_authority_hash.');
        }

        if ($this->isRootAuthored() === ($authorityPubkey !== null)) {
            throw new InvalidArgumentException('Root-authored event requires authority_pubkey=null (use rootSignatures); signer-authored event requires authority_pubkey.');
        }
    }

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_AUTHORITY_EVENT;
    }

    public function isRootAuthored(): bool
    {
        return str_starts_with($this->authorityId, 'root:epoch');
    }

    public function isGenesis(): bool
    {
        return $this->authoritySequence === 1;
    }

    public function eventHash(): string
    {
        return $this->contentHash();
    }

    /** @return array<string, mixed> hashed fields (WITHOUT signature/rootSignatures). */
    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'event_id' => $this->eventId,
            'action' => $this->action,
            'authority_id' => $this->authorityId,
            'authority_pubkey' => $this->authorityPubkey,
            'authority_sequence' => $this->authoritySequence,
            'prev_authority_hash' => $this->prevAuthorityHash,
            'payload' => $this->payload,
            'root_epoch' => $this->rootEpoch,
        ];
    }
}
