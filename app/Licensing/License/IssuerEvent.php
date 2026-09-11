<?php

namespace App\Licensing\License;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;
use InvalidArgumentException;

/**
 * Event PUBLIK, signed — satu simpul di LicenseChain forest per-issuer.
 * `sequence`/`prev_event_hash`/`issue_counter` mengikuti aturan wajib di
 * 20-license-chain.md: event pertama sequence=1 & prev_event_hash=null;
 * issue_counter naik HANYA saat action=issue.
 */
final readonly class IssuerEvent extends SignedStruct
{
    public const string ACTION_ISSUE = 'issue';

    public const string ACTION_RENEW = 'renew';

    public const string ACTION_MIGRATE = 'migrate';

    public const string ACTION_REVOKE = 'revoke';

    /** @param string[] $authorizationRefs hash ResellerCert/QuotaTopup/dsb yang mengesahkan aksi ini */
    public function __construct(
        public string $networkId,
        public string $eventId,
        public string $issuerPubkey,
        public string $issuerCertId,
        public int $sequence,
        public ?string $prevEventHash,
        public int $issueCounter,
        public string $action,
        public string $licenseCommitment,
        public ?string $replacesCommitment,
        public int $issuedAt,
        public array $authorizationRefs,
        public ?string $signature = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {
        if (! in_array($action, [self::ACTION_ISSUE, self::ACTION_RENEW, self::ACTION_MIGRATE, self::ACTION_REVOKE], true)) {
            throw new InvalidArgumentException("IssuerEvent action tak dikenal: {$action}");
        }

        if ($sequence === 1 && $prevEventHash !== null) {
            throw new InvalidArgumentException('Event genesis (sequence=1) tidak boleh punya prev_event_hash.');
        }

        if ($sequence < 1) {
            throw new InvalidArgumentException('sequence wajib >= 1.');
        }
    }

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_LICENSE_EVENT;
    }

    public function eventHash(): string
    {
        return $this->contentHash();
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->eventId, $this->issuerPubkey, $this->issuerCertId,
            $this->sequence, $this->prevEventHash, $this->issueCounter, $this->action,
            $this->licenseCommitment, $this->replacesCommitment, $this->issuedAt,
            $this->authorizationRefs, $signature, $this->schemaVersion,
        );
    }

    /** @return array<string, mixed> field yang di-hash/ditandatangani (TANPA signature). */
    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'event_id' => $this->eventId,
            'issuer_pubkey' => $this->issuerPubkey,
            'issuer_cert_id' => $this->issuerCertId,
            'sequence' => $this->sequence,
            'prev_event_hash' => $this->prevEventHash,
            'issue_counter' => $this->issueCounter,
            'action' => $this->action,
            'license_commitment' => $this->licenseCommitment,
            'replaces_commitment' => $this->replacesCommitment,
            'issued_at' => $this->issuedAt,
            'authorization_refs' => array_values($this->authorizationRefs),
        ];
    }
}
