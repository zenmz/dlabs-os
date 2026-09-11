<?php

namespace Tests\Unit\Wallet;

use App\Wallet\AccountId;
use App\Wallet\Amount\FineMg;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Ledger\Conservation;
use App\Wallet\Ledger\PoolCheckpoint;
use App\Wallet\Ledger\SettlementCommit;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsSampleStructs;

/**
 * Invariant yang sudah bisa ditegakkan di F0 — sebelum ada ledger, jaringan,
 * maupun UI. Semuanya berupa fungsi murni atas struct, jadi tidak ada alasan
 * menundanya ke fase berikutnya.
 */
class StructInvariantTest extends TestCase
{
    use BuildsSampleStructs;

    public function test_account_id_adalah_hash_master_pubkey_dan_terikat_domain(): void
    {
        $master = $this->keypair(31)['public_hex'];

        $this->assertTrue(AccountId::matches(AccountId::derive($master), $master));
        $this->assertFalse(AccountId::matches(AccountId::derive($master), $this->keypair(32)['public_hex']));

        // Prefix domain wajib: hash polos atas pubkey TIDAK boleh cocok, kalau
        // tidak identifier DWallet bisa disalahartikan sebagai identifier
        // protokol lain yang kebetulan juga meng-hash pubkey.
        $this->assertNotSame(hash('sha256', hex2bin($master)), AccountId::derive($master));
    }

    public function test_binding_dengan_account_id_yang_tak_cocok_master_key_terdeteksi(): void
    {
        $sah = $this->sampleWalletBindingCert();
        $this->assertTrue($sah->accountIdConsistent());

        $palsu = new WalletBindingCert(
            bindingId: $sah->bindingId,
            poolId: $sah->poolId,
            memberId: $sah->memberId,
            accountId: AccountId::derive($this->keypair(99)['public_hex']), // milik master key LAIN
            walletMasterPubkey: $sah->walletMasterPubkey,
            activeSpendPubkey: $sah->activeSpendPubkey,
            transportEndpointIds: $sah->transportEndpointIds,
            walletLabel: $sah->walletLabel,
            keyVersion: $sah->keyVersion,
            recoveryPolicyRef: $sah->recoveryPolicyRef,
            status: $sah->status,
        );

        $this->assertFalse(
            $palsu->accountIdConsistent(),
            'binding dgn account_id milik master key lain lolos — invariant identitas bocor'
        );
    }

    public function test_dua_sumbu_status_fail_closed_dengan_cara_yang_sama(): void
    {
        $binding = $this->sampleWalletBindingCert();
        $member = $this->sampleMembershipCert();

        $this->assertTrue($binding->canTransact() && $member->canTransact());

        foreach ([WalletBindingCert::STATUS_FROZEN, WalletBindingCert::STATUS_RETIRED] as $status) {
            $beku = new WalletBindingCert(
                bindingId: $binding->bindingId,
                poolId: $binding->poolId,
                memberId: $binding->memberId,
                accountId: $binding->accountId,
                walletMasterPubkey: $binding->walletMasterPubkey,
                activeSpendPubkey: $binding->activeSpendPubkey,
                transportEndpointIds: $binding->transportEndpointIds,
                walletLabel: $binding->walletLabel,
                keyVersion: $binding->keyVersion,
                recoveryPolicyRef: $binding->recoveryPolicyRef,
                status: $status,
            );

            $this->assertFalse($beku->canTransact(), "binding {$status} masih boleh bertransaksi");
        }
    }

    public function test_settlement_id_wajib_content_addressed(): void
    {
        $commit = $this->sampleSettlementCommit();

        $this->assertTrue($commit->idConsistent());

        // ID yang "kebetulan ditebak" pihak lain tidak akan pernah cocok isinya.
        $ditebak = new SettlementCommit(
            settlementId: str_repeat('ab', 32),
            fromIssuerId: $commit->fromIssuerId,
            toIssuerId: $commit->toIssuerId,
            assetSpecId: $commit->assetSpecId,
            senderMemberId: $commit->senderMemberId,
            senderAccountId: $commit->senderAccountId,
            senderBindingRef: $commit->senderBindingRef,
            recipientMemberId: $commit->recipientMemberId,
            recipientAccountId: $commit->recipientAccountId,
            recipientBindingRef: $commit->recipientBindingRef,
            sourceLockTxRef: $commit->sourceLockTxRef,
            quoteId: $commit->quoteId,
            grossSource: $commit->grossSource,
            recipientCredit: $commit->recipientCredit,
            assetFeeCredits: $commit->assetFeeCredits,
            sourceAllocationRefs: $commit->sourceAllocationRefs,
            destinationAllocationEffect: $commit->destinationAllocationEffect,
            quotePolicyHash: $commit->quotePolicyHash,
            settlementMode: $commit->settlementMode,
            createdAt: $commit->createdAt,
            commitDeadline: $commit->commitDeadline,
        );

        $this->assertFalse($ditebak->idConsistent());
    }

    public function test_gross_sama_dengan_credit_plus_fee(): void
    {
        $this->assertTrue($this->sampleSettlementCommit()->amountsBalanced());
    }

    public function test_fee_gram_dan_fee_fiat_tidak_boleh_hadir_bersamaan(): void
    {
        $commit = $this->sampleSettlementCommit();
        $this->assertTrue($commit->feeChannelExclusive());

        $doubleCharge = new SettlementCommit(
            settlementId: $commit->settlementId,
            fromIssuerId: $commit->fromIssuerId,
            toIssuerId: $commit->toIssuerId,
            assetSpecId: $commit->assetSpecId,
            senderMemberId: $commit->senderMemberId,
            senderAccountId: $commit->senderAccountId,
            senderBindingRef: $commit->senderBindingRef,
            recipientMemberId: $commit->recipientMemberId,
            recipientAccountId: $commit->recipientAccountId,
            recipientBindingRef: $commit->recipientBindingRef,
            sourceLockTxRef: $commit->sourceLockTxRef,
            quoteId: $commit->quoteId,
            grossSource: $commit->grossSource,
            recipientCredit: $commit->recipientCredit,
            assetFeeCredits: $commit->assetFeeCredits, // role asset_network_fee
            sourceAllocationRefs: $commit->sourceAllocationRefs,
            destinationAllocationEffect: $commit->destinationAllocationEffect,
            quotePolicyHash: $commit->quotePolicyHash,
            settlementMode: SettlementCommit::MODE_ASSET_CREDIT,
            createdAt: $commit->createdAt,
            commitDeadline: $commit->commitDeadline,
            dlabsFiatFee: [ // ...DAN fee fiat sekaligus
                'currency' => 'IDR',
                'amount_minor' => 2_500,
                'policy_ref' => 'dlabsfeepolicy_v1',
                'payment_receipt_ref' => null,
            ],
        );

        $this->assertFalse($doubleCharge->feeChannelExclusive(), 'double-charge fee DLabs lolos');
    }

    public function test_checkpoint_final_hanya_lewat_finality_cert(): void
    {
        $final = $this->samplePoolCheckpoint();
        $this->assertTrue($final->isFinal());

        // monitor_signature tunggal & external anchor TIDAK membuat final —
        // hanya QuorumBond finality cert yang boleh menutup checkpoint.
        $anchorSaja = new PoolCheckpoint(
            issuerId: $final->issuerId,
            assetSpecId: $final->assetSpecId,
            ledgerEpoch: $final->ledgerEpoch,
            upToSequence: $final->upToSequence,
            blockHash: $final->blockHash,
            accountStateRoot: $final->accountStateRoot,
            circulatingSupply: $final->circulatingSupply,
            locksTotal: $final->locksTotal,
            allocationRefsRoot: $final->allocationRefsRoot,
            trustDirectoryCheckpointRef: $final->trustDirectoryCheckpointRef,
            settlementCheckpointRefs: $final->settlementCheckpointRefs,
            createdAt: $final->createdAt,
            finalityCert: null,
            externalAnchorRef: 'anchor_batch_9',
        );

        $this->assertFalse($anchorSaja->isFinal(), 'checkpoint ter-anchor tanpa finality_cert dianggap final');
    }

    public function test_finality_cert_untuk_sequence_lain_tidak_membuat_final(): void
    {
        $c = $this->samplePoolCheckpoint();

        $mismatch = new PoolCheckpoint(
            issuerId: $c->issuerId,
            assetSpecId: $c->assetSpecId,
            ledgerEpoch: $c->ledgerEpoch,
            upToSequence: $c->upToSequence,
            blockHash: $c->blockHash,
            accountStateRoot: $c->accountStateRoot,
            circulatingSupply: $c->circulatingSupply,
            locksTotal: $c->locksTotal,
            allocationRefsRoot: $c->allocationRefsRoot,
            trustDirectoryCheckpointRef: $c->trustDirectoryCheckpointRef,
            settlementCheckpointRefs: $c->settlementCheckpointRefs,
            createdAt: $c->createdAt,
            finalityCert: ['finality_monitor_quorum_cert_ref' => 'q', 'monitor_leader_id' => 'm', 'lease_seq' => 9, 'up_to_sequence' => $c->upToSequence - 1],
        );

        $this->assertFalse($mismatch->isFinal(), 'finality_cert untuk sequence lain diterima');
    }

    public function test_persamaan_konservasi_dan_rantai_reserve(): void
    {
        $debits = [FineMg::of(1_008_500)];
        $credits = [FineMg::of(1_000_000), FineMg::of(5_000), FineMg::of(3_500)];

        $this->assertTrue(Conservation::metalBalanced($debits, $credits));
        $this->assertFalse(Conservation::metalBalanced($debits, [FineMg::of(1_000_000)]));

        $this->assertTrue(Conservation::reserveChainHolds(FineMg::of(100), FineMg::of(90), FineMg::of(90)));
        $this->assertFalse(
            Conservation::reserveChainHolds(FineMg::of(89), FineMg::of(90), FineMg::of(90)),
            'reserve lebih kecil dari allocated tapi dianggap sah'
        );
        $this->assertFalse(
            Conservation::reserveChainHolds(FineMg::of(100), FineMg::of(90), FineMg::of(91)),
            'liability melebihi allocated tapi dianggap sah'
        );
    }

    public function test_lock_memindah_saldo_tanpa_menambah_liability(): void
    {
        $available = Conservation::available(FineMg::of(1_000), FineMg::of(200), FineMg::of(300));
        $this->assertSame(500, $available->toInt());

        // available + locks tetap sama sebelum & sesudah lock — lock cuma
        // memindah available -> locked.
        $this->assertSame(800, Conservation::liabilityFromBalances($available, FineMg::of(300))->toInt());
        $this->assertSame(800, Conservation::liabilityFromBalances(FineMg::of(800), FineMg::zero())->toInt());
    }
}
