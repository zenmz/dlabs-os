<?php

namespace App\Wallet\Cert;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Keanggotaan seorang member di satu pool (10-identity-and-trust-net.md
 * §MembershipCert). Diterbitkan membership operator/issuer setelah endorsement
 * cukup.
 *
 * `endorsementRefs` tetap tercatat selamanya walau introducer-nya kemudian
 * `suspended`/`exited`: endorsement adalah **tindakan titik-waktu**, dan cert
 * yang sudah terbit tidak jatuh invalid retroaktif hanya karena penjaminnya
 * keluar — kalau tidak, keluarnya satu orang bisa meruntuhkan rantai trust
 * banyak member. Pola mencurigakan memicu review governance, bukan pembatalan
 * otomatis.
 */
final readonly class MembershipCert extends SignedStruct
{
    public const string STATUS_PENDING = 'pending';

    public const string STATUS_ACTIVE = 'active';

    public const string STATUS_SUSPENDED = 'suspended';

    public const string STATUS_EXITED = 'exited';

    /** @param  list<string>  $endorsementRefs */
    public function __construct(
        public string $memberId,
        public string $poolId,
        public string $memberIdentityPubkey,
        public string $memberProfileHash,
        public array $endorsementRefs,
        public int $validFrom,
        public string $status,
        public string $issuerId,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_MEMBERSHIP_CERT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'member_id' => $this->memberId,
            'pool_id' => $this->poolId,
            'member_identity_pubkey' => $this->memberIdentityPubkey,
            'member_profile_hash' => $this->memberProfileHash,
            'endorsement_refs' => $this->endorsementRefs,
            'valid_from' => $this->validFrom,
            'status' => $this->status,
            'issuer_id' => $this->issuerId,
        ];
    }

    /**
     * Bangun ulang dari payload apa adanya — dipakai jalur ingest directory
     * (F3), yang harus menghitung `signing_bytes` yang SAMA PERSIS dengan yang
     * ditandatangani penerbitnya. Tiap field dibaca eksplisit, tanpa default:
     * field yang diam-diam terisi nilai bawaan menghasilkan signature yang
     * "tidak sah" pada objek yang sebenarnya sah, dan penyebabnya dicari di
     * tempat yang salah.
     *
     * @param  array<string, mixed>  $payload
     */
    public static function fromPayload(array $payload): self
    {
        return new self(
            memberId: (string) $payload['member_id'],
            poolId: (string) $payload['pool_id'],
            memberIdentityPubkey: (string) $payload['member_identity_pubkey'],
            memberProfileHash: (string) $payload['member_profile_hash'],
            endorsementRefs: array_map(strval(...), (array) $payload['endorsement_refs']),
            validFrom: (int) $payload['valid_from'],
            status: (string) $payload['status'],
            issuerId: (string) $payload['issuer_id'],
            schemaVersion: (int) $payload['schema_version'],
        );
    }

    /** Dua sumbu status fail-closed untuk spend — ini sumbu MEMBER. */
    public function canTransact(): bool
    {
        return $this->status === self::STATUS_ACTIVE;
    }
}
