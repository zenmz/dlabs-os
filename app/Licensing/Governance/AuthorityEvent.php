<?php

namespace App\Licensing\Governance;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;
use InvalidArgumentException;

/**
 * Forest per-authority (governance) — PARALEL ke License\IssuerEvent,
 * BUKAN chain global. `authority_id` = `signer_cert_id` (operational/
 * reseller-topup) ATAU `root:epoch{N}` (root council logis).
 * 22-license-replication-and-verification.md.
 *
 * Genesis: authority_sequence=1, prev_authority_hash=null. Root-authored
 * event (authority_id berpola `root:epoch{N}`) diverifikasi via
 * $rootSignatures (threshold M-of-N pada RootPolicy epoch N); event
 * signer_cert-authored diverifikasi via $signature tunggal terhadap
 * $authorityPubkey. TEPAT SATU dari keduanya wajib terisi.
 */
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
     * @param  array<string, mixed>  $payload  payload spesifik action (mis. QuotaTopup::toArray())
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
            throw new InvalidArgumentException("AuthorityEvent action tak dikenal: {$action}");
        }

        if ($this->authoritySequence === 1 && $this->prevAuthorityHash !== null) {
            throw new InvalidArgumentException('Event genesis (sequence=1) tidak boleh punya prev_authority_hash.');
        }

        if ($this->isRootAuthored() === ($authorityPubkey !== null)) {
            throw new InvalidArgumentException('Event root-authored wajib authority_pubkey=null (pakai rootSignatures); event signer-authored wajib authority_pubkey terisi.');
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

    /** @return array<string, mixed> field yang di-hash (TANPA signature/rootSignatures). */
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
