<?php

namespace App\Wallet\Cert;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Akta lahir sebuah pool (20-trust-architecture.md §Bootstrap). Ditandatangani
 * **Root CA DLabs** — itulah satu-satunya wewenang Root CA atas pool: mengesahkan
 * bahwa `governance_pubkeys` pool ini sah diakui network, bukan menjadi operator
 * hariannya.
 *
 * `bondGenesis` opsional dan hanya diisi pool yang mengaktifkan `QuorumBond`.
 * Ia ada di sini — bukan sebagai action `bond_lock` di dalam ledger — karena
 * aturan validasi #15 sudah berlaku sejak block pertama: bond butuh block, block
 * butuh bond. Jalan keluarnya urutan, bukan pengecualian: lot penopang bond hidup
 * di custody network dan sudah ter-attestasi sebelum pool ada
 * (20-trust-architecture.md §Bond genesis).
 */
final readonly class PoolGenesis extends SignedStruct
{
    /**
     * @param  list<array{key_id: string, pubkey: string}>  $governancePubkeys
     * @param  list<string>  $founderMemberIds
     * @param  list<string>  $custodianCertRefs
     * @param  list<string>  $assayerCertRefs
     * @param  null|array{
     *     issuer_quorum_cert_ref: string,
     *     finality_monitor_quorum_cert_ref: string,
     *     bond_refs: list<string>,
     *     exposure_cap_fine_mg: FineMg
     * }  $bondGenesis
     */
    public function __construct(
        public string $poolId,
        public string $assetSpecRef,
        public array $governancePubkeys,
        public int $governanceThreshold,
        public array $founderMemberIds,
        public string $issuerCertRef,
        public array $custodianCertRefs,
        public array $assayerCertRefs,
        public string $dlabsMemberId,
        public string $dlabsBillingCertRef,
        public int $minimumIntroducerCount,
        public string $feePolicyRef,
        public string $trustDirectoryGenesisCheckpoint,
        public int $createdAt,
        public ?int $certNotAfterCommitSequence = null,
        public ?array $bondGenesis = null,
        public string $networkId = DomainSeparation::NETWORK_ID,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_POOL_GENESIS;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'pool_id' => $this->poolId,
            'asset_spec_ref' => $this->assetSpecRef,
            'governance_pubkeys' => array_map(
                fn (array $k) => ['key_id' => $k['key_id'], 'pubkey' => $k['pubkey']],
                $this->governancePubkeys
            ),
            'governance_threshold' => $this->governanceThreshold,
            'founder_member_ids' => $this->founderMemberIds,
            'issuer_cert_ref' => $this->issuerCertRef,
            'custodian_cert_refs' => $this->custodianCertRefs,
            'assayer_cert_refs' => $this->assayerCertRefs,
            'dlabs_member_id' => $this->dlabsMemberId,
            'dlabs_billing_cert_ref' => $this->dlabsBillingCertRef,
            'minimum_introducer_count' => $this->minimumIntroducerCount,
            'fee_policy_ref' => $this->feePolicyRef,
            'trust_directory_genesis_checkpoint' => $this->trustDirectoryGenesisCheckpoint,
            'created_at' => $this->createdAt,
            // Batas berlaku cert dinilai terhadap POSISI commit di
            // SettlementCheckpoint, bukan wall-clock yang dilaporkan sendiri
            // operator — `created_at` bisa di-backdate, sequence tidak
            // (20-trust-architecture.md §Masa berlaku dan auto-renewal cert).
            'cert_not_after_commit_sequence' => $this->certNotAfterCommitSequence,
            'bond_genesis' => $this->bondGenesisPayload(),
        ];
    }

    private function bondGenesisPayload(): ?array
    {
        if ($this->bondGenesis === null) {
            return null;
        }

        return [
            'issuer_quorum_cert_ref' => $this->bondGenesis['issuer_quorum_cert_ref'],
            'finality_monitor_quorum_cert_ref' => $this->bondGenesis['finality_monitor_quorum_cert_ref'],
            'bond_refs' => $this->bondGenesis['bond_refs'],
            'exposure_cap_fine_mg' => $this->bondGenesis['exposure_cap_fine_mg']->toInt(),
        ];
    }
}
