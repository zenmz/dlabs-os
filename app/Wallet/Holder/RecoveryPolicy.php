<?php

namespace App\Wallet\Holder;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Objek konkret di balik `recovery_policy_ref` di `WalletBindingCert`
 * (32-wallet-mechanism.md §RecoveryPolicy dan pendaftaran guardian) — bukan
 * sekadar label.
 *
 * Guardian **wajib member aktif yang dikenal pool** dan **wajib menandatangani
 * ack sendiri**: guardian anonim mustahil (invariant identity-known), dan
 * guardian tidak bisa didaftarkan sepihak tanpa persetujuannya. Seluruh pool
 * melihat siapa guardian sebuah wallet — transparansi itu yang memungkinkan
 * pool mendeteksi guardian yang berkolusi.
 */
final readonly class RecoveryPolicy extends SignedStruct
{
    /** @param  list<array{member_id: string, recovery_ack_pubkey: string}>  $guardians */
    public function __construct(
        public string $policyId,
        public string $poolId,
        public string $memberId,
        public string $accountId,
        public array $guardians,
        public int $guardianQuorum,
        public bool $requireIssuerQuorum,
        public int $coolingOffHours,
        public bool $recoveryKeyEnrolled,
        public int $version,
        public ?string $successionRef = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_RECOVERY_POLICY;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'policy_id' => $this->policyId,
            'pool_id' => $this->poolId,
            'member_id' => $this->memberId,
            'account_id' => $this->accountId,
            'guardians' => $this->guardians,
            'guardian_quorum' => $this->guardianQuorum,
            'require_issuer_quorum' => $this->requireIssuerQuorum,
            'cooling_off_hours' => $this->coolingOffHours,
            'recovery_key_enrolled' => $this->recoveryKeyEnrolled,
            'succession_ref' => $this->successionRef,
            'version' => $this->version,
        ];
    }

    /**
     * **Sebuah wallet tidak boleh aktif tanpa setidaknya satu jalur recovery yang
     * bisa dieksekusi** — issuer menolak binding yang melanggar ini.
     *
     * Kalau `recovery_key_enrolled: false`, jalur master/recovery-key mungkin tak
     * tersedia, sehingga jalur guardian jadi **wajib ada** — dan "ada" di sini
     * bukan sekadar daftar nama: quorum harus ≥ 1 dan **tidak boleh melebihi
     * jumlah guardian**. Quorum 3 atas 2 guardian adalah jalur yang tampak
     * terdaftar tapi tak akan pernah bisa dijalankan, dan bentuk itulah yang
     * paling berbahaya: ia baru ketahuan saat holder benar-benar kehilangan
     * akses.
     */
    public function hasExecutablePath(): bool
    {
        $guardianPathUsable = $this->guardianQuorum >= 1 && $this->guardianQuorum <= count($this->guardians);

        if (! $this->recoveryKeyEnrolled) {
            return $guardianPathUsable;
        }

        return true;
    }

    /** Quorum yang lebih besar dari jumlah guardian selalu cacat, enrolled atau tidak. */
    public function quorumSatisfiable(): bool
    {
        return $this->guardians === []
            ? $this->guardianQuorum === 0
            : $this->guardianQuorum >= 1 && $this->guardianQuorum <= count($this->guardians);
    }

    public function guardianRegistered(string $memberId): bool
    {
        foreach ($this->guardians as $guardian) {
            if ($guardian['member_id'] === $memberId) {
                return true;
            }
        }

        return false;
    }

    public function guardianAckPubkey(string $memberId): ?string
    {
        foreach ($this->guardians as $guardian) {
            if ($guardian['member_id'] === $memberId) {
                return $guardian['recovery_ack_pubkey'];
            }
        }

        return null;
    }
}
