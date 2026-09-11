<?php

namespace App\Wallet\Cert;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Satu introducer menjamin satu calon member.
 *
 * Yang ditandatangani adalah `request_hash` — isi permintaannya —, bukan
 * `request_id`. Endorsement karena itu tidak dapat dipindahkan ke permintaan
 * lain: mengubah satu huruf nama atau menukar pubkey membuat hash-nya berubah
 * dan tanda tangannya jatuh.
 *
 * **Endorsement adalah tindakan titik-waktu.** `introducerSequence` merekam
 * pada sequence berapa status introducer dinilai; kalau ia kemudian
 * `suspended`, cert yang telanjur terbit tetap sah (10-identity-and-trust-net.md
 * §MembershipCert) — yang tidak boleh adalah menerima endorsement dari orang
 * yang SUDAH suspended saat menandatangani.
 */
final readonly class MemberEndorsement extends SignedStruct
{
    public function __construct(
        public string $endorsementId,
        public string $requestId,
        public string $requestHash,
        public string $poolId,
        public string $introducerMemberId,
        public int $introducerSequence,
        public int $endorsedAt,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_MEMBER_ENDORSEMENT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'endorsement_id' => $this->endorsementId,
            'request_id' => $this->requestId,
            'request_hash' => $this->requestHash,
            'pool_id' => $this->poolId,
            'introducer_member_id' => $this->introducerMemberId,
            'introducer_sequence' => $this->introducerSequence,
            'endorsed_at' => $this->endorsedAt,
        ];
    }

    /** @param  array<string, mixed>  $payload */
    public static function fromPayload(array $payload): self
    {
        return new self(
            endorsementId: (string) $payload['endorsement_id'],
            requestId: (string) $payload['request_id'],
            requestHash: (string) $payload['request_hash'],
            poolId: (string) $payload['pool_id'],
            introducerMemberId: (string) $payload['introducer_member_id'],
            introducerSequence: (int) $payload['introducer_sequence'],
            endorsedAt: (int) $payload['endorsed_at'],
            schemaVersion: (int) $payload['schema_version'],
        );
    }
}
