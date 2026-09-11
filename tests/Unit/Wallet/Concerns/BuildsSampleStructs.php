<?php

namespace Tests\Unit\Wallet\Concerns;

use App\Wallet\AccountId;
use App\Wallet\Amount\FineMg;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\PoolGenesis;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Holder\HolderFreezeRequest;
use App\Wallet\Holder\HolderNoticeChannel;
use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\Holder\SecondFactorDevice;
use App\Wallet\Holder\WalletActivationReceipt;
use App\Wallet\Holder\WalletRegistrationRequest;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\PoolCheckpoint;
use App\Wallet\Ledger\SettlementCommit;
use App\Wallet\Ledger\TransactionIntent;
use App\Wallet\Reserve\CustodyStatus;
use App\Wallet\Reserve\MintAuthorization;
use App\Wallet\Reserve\ReserveAllocation;
use App\Wallet\Reserve\ReserveLotAttestation;
use App\Wallet\SettlementId;
use App\Wallet\SignedStruct;

/**
 * Contoh terisi penuh untuk tujuh belas struct signed DWallet — dipakai BERSAMA oleh
 * test dan oleh generator `tests/Fixtures/wallet/golden-vectors.json`. Satu sumber,
 * supaya vektor emas tak pernah dihasilkan dari objek yang berbeda dari yang
 * diuji.
 *
 * Semua nilai deterministik (seed tetap, timestamp tetap): itu syarat supaya
 * pergeseran byte apa pun di kemudian hari terlihat sebagai kegagalan test,
 * bukan tersamar sebagai "kan datanya beda".
 */
trait BuildsSampleStructs
{
    use GeneratesTestKeys;

    /** @return array<string, SignedStruct> */
    protected function sampleStructs(): array
    {
        return [
            'pool_genesis' => $this->samplePoolGenesis(),
            'membership_cert' => $this->sampleMembershipCert(),
            'wallet_binding_cert' => $this->sampleWalletBindingCert(),
            'transaction_intent' => $this->sampleTransactionIntent(),
            'ledger_transaction' => $this->sampleLedgerTransaction(),
            'pool_block' => $this->samplePoolBlock(),
            'reserve_lot_attestation' => $this->sampleReserveLotAttestation(),
            'reserve_allocation' => $this->sampleReserveAllocation(),
            'mint_authorization' => $this->sampleMintAuthorization(),
            'pool_checkpoint' => $this->samplePoolCheckpoint(),
            'settlement_commit' => $this->sampleSettlementCommit(),
            'wallet_registration_request' => $this->sampleWalletRegistrationRequest(),
            'wallet_activation_receipt' => $this->sampleWalletActivationReceipt(),
            'recovery_policy' => $this->sampleRecoveryPolicy(),
            'second_factor_device' => $this->sampleSecondFactorDevice(),
            'holder_notice_channel' => $this->sampleHolderNoticeChannel(),
            'holder_freeze_request' => $this->sampleHolderFreezeRequest(),
        ];
    }

    /**
     * Indeks seed penandatangan per struct — dipatok EKSPLISIT, bukan diturunkan
     * dari posisi di {@see self::sampleStructs()}.
     *
     * Kalau seed mengikuti posisi, menyisipkan satu struct baru di tengah akan
     * menggeser signature semua struct sesudahnya, dan diff vektor emas jadi
     * penuh perubahan yang tak ada artinya — persis yang membuat orang berhenti
     * membaca diff dan mulai me-regenerate tanpa berpikir.
     */
    protected function signerSeedIndex(string $name): int
    {
        return match ($name) {
            'pool_genesis' => 100,
            'membership_cert' => 101,
            'wallet_binding_cert' => 102,
            'transaction_intent' => 103,
            'pool_block' => 104,
            'pool_checkpoint' => 105,
            'settlement_commit' => 106,
            'ledger_transaction' => 107,
            'reserve_lot_attestation' => 108,
            'reserve_allocation' => 109,
            'mint_authorization' => 110,
            'wallet_registration_request' => 111,
            'wallet_activation_receipt' => 112,
            'recovery_policy' => 113,
            'second_factor_device' => 114,
            'holder_notice_channel' => 115,
            'holder_freeze_request' => 116,
        };
    }

    protected function sampleWalletRegistrationRequest(): WalletRegistrationRequest
    {
        $master = $this->keypair(31)['public_hex'];

        return new WalletRegistrationRequest(
            requestId: 'walletreq_budi_0001',
            poolId: 'pool_koperasi_a',
            memberId: 'member_budi',
            accountId: AccountId::derive($master),
            walletMasterPubkey: $master,
            activeSpendPubkey: $this->keypair(32)['public_hex'],
            recoveryPolicyRef: 'recoverypolicy_budi_v1',
            transportEndpointIds: ['endpoint_budi_hp'],
            walletLabel: 'Utama',
            createdAt: 1_767_311_000,
        );
    }

    protected function sampleWalletActivationReceipt(): WalletActivationReceipt
    {
        return new WalletActivationReceipt(
            requestId: 'walletreq_budi_0001',
            accountId: AccountId::derive($this->keypair(31)['public_hex']),
            memberId: 'member_budi',
            bindingCertRef: 'binding_budi_utama',
            accountOpenTxRef: 'tx_account_open_0001',
            directoryCheckpointRef: 'tdcheckpoint_88',
            poolCheckpointRef: 'poolcheckpoint_412',
            issuedAt: 1_767_311_400,
        );
    }

    protected function sampleRecoveryPolicy(): RecoveryPolicy
    {
        return new RecoveryPolicy(
            policyId: 'recoverypolicy_budi_v1',
            poolId: 'pool_koperasi_a',
            memberId: 'member_budi',
            accountId: AccountId::derive($this->keypair(31)['public_hex']),
            guardians: [
                ['member_id' => 'member_rani', 'recovery_ack_pubkey' => $this->keypair(41)['public_hex']],
                ['member_id' => 'member_dedi', 'recovery_ack_pubkey' => $this->keypair(42)['public_hex']],
                ['member_id' => 'member_sari', 'recovery_ack_pubkey' => $this->keypair(43)['public_hex']],
            ],
            guardianQuorum: 2,
            requireIssuerQuorum: true,
            coolingOffHours: 72,
            recoveryKeyEnrolled: true,
            version: 1,
        );
    }

    protected function sampleSecondFactorDevice(): SecondFactorDevice
    {
        return new SecondFactorDevice(
            deviceId: 'device_budi_kedua',
            accountId: AccountId::derive($this->keypair(31)['public_hex']),
            publicKey: $this->keypair(51)['public_hex'],
            registeredAt: 1_767_312_000,
        );
    }

    protected function sampleHolderNoticeChannel(): HolderNoticeChannel
    {
        return new HolderNoticeChannel(
            channelId: 'noticechannel_budi_1',
            accountId: AccountId::derive($this->keypair(31)['public_hex']),
            channelType: HolderNoticeChannel::TYPE_PUSH_SECOND_FACTOR,
            destinationRef: 'device_budi_kedua',
            registeredAt: 1_767_312_100,
        );
    }

    protected function sampleHolderFreezeRequest(): HolderFreezeRequest
    {
        return new HolderFreezeRequest(
            requestId: 'freezereq_0001',
            accountId: AccountId::derive($this->keypair(31)['public_hex']),
            initiatedBy: HolderFreezeRequest::BY_GUARDIAN,
            requestedAt: 1_767_400_500,
            guardianMemberId: 'member_rani',
            reason: 'aktivitas mencurigakan dilaporkan guardian',
        );
    }

    protected function samplePoolGenesis(): PoolGenesis
    {
        return new PoolGenesis(
            poolId: 'pool_koperasi_a',
            assetSpecRef: 'assetspec_gold_995_v1',
            governancePubkeys: [
                ['key_id' => 'gov-1', 'pubkey' => $this->keypair(11)['public_hex']],
                ['key_id' => 'gov-2', 'pubkey' => $this->keypair(12)['public_hex']],
                ['key_id' => 'gov-3', 'pubkey' => $this->keypair(13)['public_hex']],
            ],
            governanceThreshold: 2,
            founderMemberIds: ['member_founder_1', 'member_founder_2'],
            issuerCertRef: 'issuercert_a_v1',
            custodianCertRefs: ['custodiancert_vault_utama'],
            assayerCertRefs: ['assayercert_lab_1'],
            dlabsMemberId: 'member_dlabs',
            dlabsBillingCertRef: 'dlabsbilling_v1',
            minimumIntroducerCount: 2,
            feePolicyRef: 'dlabsfeepolicy_v1',
            trustDirectoryGenesisCheckpoint: 'tdcheckpoint_genesis',
            createdAt: 1_767_225_600,
            certNotAfterCommitSequence: 500_000,
            bondGenesis: [
                'issuer_quorum_cert_ref' => 'issuerquorum_v1',
                'finality_monitor_quorum_cert_ref' => 'finalitymonitorquorum_v1',
                'bond_refs' => ['bond_issuer_1', 'bond_monitor_1'],
                'exposure_cap_fine_mg' => FineMg::of(50_000_000),
            ],
        );
    }

    protected function sampleMembershipCert(): MembershipCert
    {
        return new MembershipCert(
            memberId: 'member_budi',
            poolId: 'pool_koperasi_a',
            memberIdentityPubkey: $this->keypair(21)['public_hex'],
            memberProfileHash: str_repeat('a1', 32),
            endorsementRefs: ['endorsement_rani', 'endorsement_dedi'],
            validFrom: 1_767_312_000,
            status: MembershipCert::STATUS_ACTIVE,
            issuerId: 'issuer_a',
        );
    }

    protected function sampleWalletBindingCert(): WalletBindingCert
    {
        $master = $this->keypair(31)['public_hex'];

        return new WalletBindingCert(
            bindingId: 'binding_budi_utama',
            poolId: 'pool_koperasi_a',
            memberId: 'member_budi',
            accountId: AccountId::derive($master),
            walletMasterPubkey: $master,
            activeSpendPubkey: $this->keypair(32)['public_hex'],
            transportEndpointIds: ['endpoint_budi_hp'],
            walletLabel: 'Utama',
            keyVersion: 1,
            recoveryPolicyRef: 'recoverypolicy_budi_v1',
            status: WalletBindingCert::STATUS_ACTIVE,
        );
    }

    protected function sampleTransactionIntent(): TransactionIntent
    {
        return new TransactionIntent(
            intentId: 'intent_0001',
            action: 'transfer',
            memberId: 'member_budi',
            accountId: AccountId::derive($this->keypair(31)['public_hex']),
            walletBindingRef: 'binding_budi_utama',
            accountSeq: 7,
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            validUntil: 1_767_398_400,
            expectedLedgerCheckpoint: 'poolcheckpoint_412',
            policyBundleHash: str_repeat('b2', 32),
            payloadBody: [
                'debits' => [['account_id' => 'acct_budi', 'fine_mg' => 1_008_500]],
                'credits' => [
                    ['account_id' => 'acct_rani', 'fine_mg' => 1_000_000, 'role' => 'recipient'],
                    ['account_id' => 'acct_issuer_fee', 'fine_mg' => 5_000, 'role' => 'issuer_fee'],
                    ['account_id' => 'acct_dlabs', 'fine_mg' => 3_500, 'role' => 'asset_network_fee'],
                ],
            ],
            holderSpendPubkey: $this->keypair(32)['public_hex'],
            pluginIntegrityRef: 'manifest_dwallet_1.0.0',
        );
    }

    protected function sampleLedgerTransaction(): LedgerTransaction
    {
        return new LedgerTransaction(
            intentRef: 'intent_0001',
            action: Action::Transfer,
            subjectAccountId: 'acct_budi',
            subjectMemberId: 'member_budi',
            subjectBindingRef: 'binding_budi_utama',
            accountSeq: 7,
            debits: [
                new Debit('member_budi', 'acct_budi', 'binding_budi_utama', FineMg::of(1_008_500)),
            ],
            credits: [
                new Credit('member_rani', 'acct_rani', 'binding_rani_utama', FineMg::of(1_000_000), CreditRole::Recipient),
                new Credit('issuer_a', 'acct_issuer_fee', 'binding_issuer_a', FineMg::of(5_000), CreditRole::IssuerFee),
                new Credit('member_dlabs', 'acct_dlabs', 'binding_dlabs', FineMg::of(3_500), CreditRole::AssetNetworkFee),
            ],
            policyBundleHash: str_repeat('b2', 32),
            acceptedAt: 1_767_398_000,
            issuerSequence: 4_120,
        );
    }

    protected function samplePoolBlock(): PoolBlock
    {
        return PoolBlock::of(
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            ledgerEpoch: 1,
            sequence: 413,
            prevBlockHash: str_repeat('c3', 32),
            createdAt: 1_767_398_000,
            trustDirectoryCheckpointRef: 'tdcheckpoint_88',
            policyBundleHash: str_repeat('b2', 32),
            // `transactions_root` dihitung dari isinya lewat `of()` — bukan
            // string hiasan seperti sebelumnya. Sejak transaksi keluar dari
            // payload yang ditandatangani, root inilah SATU-SATUNYA yang
            // mengunci isi block.
            transactions: [$this->sampleLedgerTransaction()],
        );
    }

    protected function sampleReserveLotAttestation(): ReserveLotAttestation
    {
        return new ReserveLotAttestation(
            lotId: 'lot_2026_001',
            assetSpecId: 'assetspec_gold_995_v1',
            barOrPackageSerials: ['SN-0001', 'SN-0002'],
            grossMass: FineMg::of(1_000_000_000),
            finenessPpm: 995_000,
            // 1.000.000.000 mg × 995.000 ppm = 995.000.000 mg fine. Dibulatkan
            // KE BAWAH: logam yang diklaim tak boleh lebih dari yang terbukti.
            fineMilligram: FineMg::of(995_000_000),
            assayMethod: 'fire_assay',
            assayReportHash: str_repeat('c3', 32),
            assayerCertRef: 'assayercert_lab_1',
            custodianId: 'custodian_vault_utama',
            vaultLocationRef: 'vault_utama_r1',
            custodyStatus: CustodyStatus::Eligible,
            receivedAt: 1_767_225_600,
            signatures: [
                'assayer' => 'assayercert_lab_1',
                'custodian' => 'custodiancert_vault_utama',
                'allocation_authority' => 'allocationauthority_v1',
            ],
        );
    }

    protected function sampleReserveAllocation(): ReserveAllocation
    {
        return new ReserveAllocation(
            allocationId: 'allocation_a_17',
            lotId: 'lot_2026_001',
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            allocated: FineMg::of(500_000_000),
            issuedLiability: FineMg::of(410_000_000),
            activeLock: FineMg::of(2_500_000),
            status: ReserveAllocation::STATUS_ACTIVE,
            sequence: 412,
            signatures: [
                'allocation_authority' => 'allocationauthority_v1',
                'custodian' => 'custodiancert_vault_utama',
            ],
        );
    }

    protected function sampleMintAuthorization(): MintAuthorization
    {
        return new MintAuthorization(
            mintAuthorizationId: 'mintauth_0042',
            allocationId: 'allocation_a_17',
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            liabilityIncrease: FineMg::of(1_000_000),
            metalCredits: [
                ['account_id' => 'acct_budi', 'role' => 'recipient', 'fine_mg' => FineMg::of(996_500)],
                ['account_id' => 'acct_issuer_fee', 'role' => 'issuer_fee', 'fine_mg' => FineMg::of(2_000)],
                ['account_id' => 'acct_dlabs', 'role' => 'asset_network_fee', 'fine_mg' => FineMg::of(1_500)],
            ],
            policyBundleHash: str_repeat('b2', 32),
            signatures: [
                'allocation_authority' => 'allocationauthority_v1',
                'issuer' => 'issuercert_a_v1',
            ],
        );
    }

    protected function samplePoolCheckpoint(): PoolCheckpoint
    {
        return new PoolCheckpoint(
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            ledgerEpoch: 1,
            upToSequence: 413,
            blockHash: str_repeat('e5', 32),
            accountStateRoot: str_repeat('f6', 32),
            circulatingSupply: FineMg::of(910_000_000),
            locksTotal: FineMg::of(2_500_000),
            allocationRefsRoot: str_repeat('07', 32),
            trustDirectoryCheckpointRef: 'tdcheckpoint_88',
            settlementCheckpointRefs: ['settlementcheckpoint_12'],
            createdAt: 1_767_398_100,
            finalityCert: [
                'finality_monitor_quorum_cert_ref' => 'finalitymonitorquorum_v1',
                'monitor_leader_id' => 'monitor_2',
                'lease_seq' => 9,
                'up_to_sequence' => 413,
            ],
            externalAnchorRef: null,
        );
    }

    protected function sampleSettlementCommit(): SettlementCommit
    {
        $createdAt = 1_767_400_000;

        return new SettlementCommit(
            settlementId: SettlementId::derive(
                'issuer_a',
                'issuer_b',
                'acct_budi',
                'acct_sari',
                'tx_lock_0007',
                $createdAt,
                'quote_77',
            ),
            fromIssuerId: 'issuer_a',
            toIssuerId: 'issuer_b',
            assetSpecId: 'assetspec_gold_995_v1',
            senderMemberId: 'member_budi',
            senderAccountId: 'acct_budi',
            senderBindingRef: 'binding_budi_utama',
            recipientMemberId: 'member_sari',
            recipientAccountId: 'acct_sari',
            recipientBindingRef: 'binding_sari_utama',
            sourceLockTxRef: 'tx_lock_0007',
            quoteId: 'quote_77',
            grossSource: FineMg::of(2_004_000),
            recipientCredit: FineMg::of(2_000_000),
            assetFeeCredits: [
                [
                    'account_id' => 'acct_dlabs',
                    'pool_id' => 'issuer_a',
                    'role' => 'asset_network_fee',
                    'fine_mg' => FineMg::of(4_000),
                ],
            ],
            sourceAllocationRefs: ['allocation_a_17'],
            destinationAllocationEffect: 'allocation_b_09',
            quotePolicyHash: str_repeat('18', 32),
            settlementMode: SettlementCommit::MODE_ASSET_CREDIT,
            createdAt: $createdAt,
            commitDeadline: $createdAt + 1_800,
        );
    }
}
