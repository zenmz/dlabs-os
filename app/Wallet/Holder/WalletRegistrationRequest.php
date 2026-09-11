<?php

namespace App\Wallet\Holder;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Permintaan registrasi wallet ke issuer (12-wallet-creation.md §4).
 *
 * Yang menyeberang cuma **public key**. Tak ada satu pun field di sini yang
 * memuat materi privat, dan itu bukan kebetulan penulisan melainkan hal yang
 * diuji langsung: `NoPrivateKeyEgressTest` mencari seed yang benar-benar dipakai
 * skenario di dalam JSON kanonik payload ini.
 *
 * Dua signature dengan peran berbeda, dan keduanya perlu:
 * - `master_signature` membuktikan requester **menguasai** master key yang
 *   menghasilkan `account_id` (proof-of-possession);
 * - `member_signature` (oleh `member_identity_key`) menyatakan account itu
 *   **milik member tersebut**.
 * Tanpa yang pertama, siapa pun bisa mendaftarkan account atas master pubkey
 * orang lain; tanpa yang kedua, member yang sah bisa disamar orang lain.
 * Karena itu keduanya disimpan di luar payload dan diverifikasi terpisah.
 */
final readonly class WalletRegistrationRequest extends SignedStruct
{
    /** @param  list<string>  $transportEndpointIds */
    public function __construct(
        public string $requestId,
        public string $poolId,
        public string $memberId,
        public string $accountId,
        public string $walletMasterPubkey,
        public string $activeSpendPubkey,
        public string $recoveryPolicyRef,
        public array $transportEndpointIds,
        public string $walletLabel,
        public int $createdAt,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_WALLET_REGISTRATION_REQUEST;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'request_id' => $this->requestId,
            'pool_id' => $this->poolId,
            'member_id' => $this->memberId,
            'account_id' => $this->accountId,
            'wallet_master_pubkey' => $this->walletMasterPubkey,
            'active_spend_pubkey' => $this->activeSpendPubkey,
            'recovery_policy_ref' => $this->recoveryPolicyRef,
            'transport_endpoint_ids' => $this->transportEndpointIds,
            'wallet_label' => $this->walletLabel,
            'created_at' => $this->createdAt,
        ];
    }
}
