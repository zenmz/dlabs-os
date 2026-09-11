<?php

namespace App\Wallet\Cert;

use App\Wallet\AccountId;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Pengikat `account_id` ke `member_id` (10-identity-and-trust-net.md
 * §WalletBindingCert). Tanpa binding aktif, sebuah alamat wallet tak dapat
 * mengirim maupun menerima aset — tidak ada wallet "liar" di dalam pool.
 *
 * `accountIdConsistent()` menegakkan relasi `account_id ≡ hash(master pubkey)`
 * di level struct, bukan cuma di validasi issuer: cek itu berlaku selamanya,
 * dan satu-satunya cara memastikan ia tak pernah dilonggarkan diam-diam adalah
 * menaruhnya sedekat mungkin dengan datanya.
 */
final readonly class WalletBindingCert extends SignedStruct
{
    public const string STATUS_ACTIVE = 'active';

    public const string STATUS_FROZEN = 'frozen';

    public const string STATUS_RETIRED = 'retired';

    /** @param  list<string>  $transportEndpointIds */
    public function __construct(
        public string $bindingId,
        public string $poolId,
        public string $memberId,
        public string $accountId,
        public string $walletMasterPubkey,
        public string $activeSpendPubkey,
        public array $transportEndpointIds,
        public string $walletLabel,
        public int $keyVersion,
        public string $recoveryPolicyRef,
        public string $status,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    /**
     * Bangun ulang dari payload apa adanya (F3, jalur ingest directory) — sama
     * alasannya dengan {@see MembershipCert::fromPayload()}: signature hanya
     * dapat diverifikasi kalau byte-nya tersusun ulang persis seperti semula.
     *
     * @param  array<string, mixed>  $payload
     */
    public static function fromPayload(array $payload): self
    {
        return new self(
            bindingId: (string) $payload['binding_id'],
            poolId: (string) $payload['pool_id'],
            memberId: (string) $payload['member_id'],
            accountId: (string) $payload['account_id'],
            walletMasterPubkey: (string) $payload['wallet_master_pubkey'],
            activeSpendPubkey: (string) $payload['active_spend_pubkey'],
            transportEndpointIds: array_map(strval(...), (array) $payload['transport_endpoint_ids']),
            walletLabel: (string) $payload['wallet_label'],
            keyVersion: (int) $payload['key_version'],
            recoveryPolicyRef: (string) $payload['recovery_policy_ref'],
            status: (string) $payload['status'],
            schemaVersion: (int) $payload['schema_version'],
        );
    }

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_WALLET_BINDING_CERT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'binding_id' => $this->bindingId,
            'pool_id' => $this->poolId,
            'member_id' => $this->memberId,
            'account_id' => $this->accountId,
            'wallet_master_pubkey' => $this->walletMasterPubkey,
            'active_spend_pubkey' => $this->activeSpendPubkey,
            'transport_endpoint_ids' => $this->transportEndpointIds,
            'wallet_label' => $this->walletLabel,
            'key_version' => $this->keyVersion,
            'recovery_policy_ref' => $this->recoveryPolicyRef,
            'status' => $this->status,
        ];
    }

    public function accountIdConsistent(): bool
    {
        return AccountId::matches($this->accountId, $this->walletMasterPubkey);
    }

    /** Dua sumbu status fail-closed untuk spend — ini sumbu BINDING. */
    public function canTransact(): bool
    {
        return $this->status === self::STATUS_ACTIVE;
    }
}
