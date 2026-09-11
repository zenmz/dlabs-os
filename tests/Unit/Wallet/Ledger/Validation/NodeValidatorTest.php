<?php

namespace Tests\Unit\Wallet\Ledger\Validation;

use App\Wallet\Amount\FineMg;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\SettlementCommit;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Ledger\TransactionIntent;
use App\Wallet\Ledger\Validation\SignedIntent;
use App\Wallet\Ledger\Validation\ValidationReport;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsValidationScenario;

/**
 * Aturan #1–#13 diuji dari sisi PENYERANG: tiap test menyusun block yang
 * seharusnya ditolak, lalu menuntut **nomor aturan** yang menolaknya. Menuntut
 * "ditolak" saja tidak cukup — block yang cacat biasanya melanggar lebih dari
 * satu hal, dan asersi yang tak menyebut nomor akan tetap hijau di hari aturan
 * yang dimaksud berhenti bekerja.
 */
class NodeValidatorTest extends TestCase
{
    use BuildsValidationScenario;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootScenario();
    }

    private ?PoolBlock $genesis = null;

    /**
     * `$prev` default-nya block genesis yang dibuat {@see self::openedState()}.
     *
     * Dirantai dengan benar bukan demi kerapian: block yang prev-nya sengaja
     * dibiarkan kosong akan MELANGGAR aturan #3 juga, dan asersi yang cuma
     * menuntut "aturan #N ikut gagal" jadi lulus di tengah kebisingan. Dengan
     * rantai yang benar, tiap test bisa menuntut himpunan kegagalan yang PERSIS.
     */
    private function report(PoolBlock $block, string $signature, ?PoolBlock $prev = null, ?LedgerState $state = null): ValidationReport
    {
        return $this->validator()->validateBlock(
            $block,
            $prev ?? ($block->sequence === 0 ? null : $this->genesis),
            $state ?? LedgerState::empty(),
            $this->issuerPubkey(),
            $signature,
        );
    }

    private function openedState(string ...$holderNames): LedgerState
    {
        $txs = [];

        foreach ($holderNames as $name) {
            $txs[] = $this->authorizedTx(Action::AccountOpen, $name, 0);
        }

        [$this->genesis] = $this->signedBlock(0, $txs);

        return LedgerFold::foldBlocks([$this->genesis]);
    }

    private function debit(string $holderName, int $fineMg): Debit
    {
        $h = $this->holders[$holderName];

        return new Debit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($fineMg));
    }

    private function credit(string $holderName, int $fineMg, CreditRole $role = CreditRole::Recipient): Credit
    {
        $h = $this->holders[$holderName];

        return new Credit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($fineMg), $role);
    }

    public function test_block_genesis_yang_benar_lolos_seluruh_aturan_yang_ditegakkan(): void
    {
        // Kontrol pembanding. Tanpa ini, sebelas test penolakan di bawah bisa
        // saja lulus semua karena validatornya menolak SEGALANYA.
        [$block, $sig] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);

        $report = $this->report($block, $sig);

        $this->assertSame([], $report->failedNumbers(), 'block sah tertolak: '.$report->summary());
        $this->assertTrue($report->isAcceptable());
    }

    public function test_rule_01_schema_version_tak_didukung(): void
    {
        $tx = $this->authorizedTx(Action::AccountOpen, 'budi', 0);
        [$block, $sig] = $this->signedBlock(0, [$tx]);

        $palsu = new PoolBlock(
            issuerId: $block->issuerId,
            assetSpecId: $block->assetSpecId,
            ledgerEpoch: $block->ledgerEpoch,
            sequence: $block->sequence,
            prevBlockHash: $block->prevBlockHash,
            createdAt: $block->createdAt,
            trustDirectoryCheckpointRef: $block->trustDirectoryCheckpointRef,
            policyBundleHash: $block->policyBundleHash,
            transactionsRoot: $block->transactionsRoot,
            transactions: $block->transactions,
            schemaVersion: 99,
        );

        $this->assertContains(1, $this->report($palsu, $sig)->failedNumbers());
    }

    public function test_rule_03_prev_block_hash_tidak_menunjuk_pendahulunya(): void
    {
        [$blok0] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);
        $state = LedgerFold::foldBlocks([$blok0]);

        // Sequence rapi 0→1, tapi prev menunjuk hash lain: dua sejarah berbeda
        // yang kebetulan bernomor berurutan.
        $tx = $this->authorizedTx(Action::KeyRotate, 'budi', 1);
        $palsu = PoolBlock::of(
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            ledgerEpoch: 1,
            sequence: 1,
            prevBlockHash: str_repeat('ab', 32),
            createdAt: 1_767_398_001,
            trustDirectoryCheckpointRef: 'tdcheckpoint_88',
            policyBundleHash: $this->policyHash,
            transactions: [$tx],
        );

        $report = $this->report($palsu, $palsu->signWith($this->issuerSeed()), $blok0, $state);
        $this->assertContains(3, $report->failedNumbers());
    }

    public function test_rule_04_signature_issuer_dari_kunci_lain(): void
    {
        [$block] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);
        $signatureOrangLain = $block->signWith($this->seed(999));

        $this->assertContains(4, $this->report($block, $signatureOrangLain)->failedNumbers());
    }

    public function test_rule_04_body_ditukar_setelah_header_ditandatangani(): void
    {
        [$block, $sig] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);

        $ditukar = new PoolBlock(
            issuerId: $block->issuerId,
            assetSpecId: $block->assetSpecId,
            ledgerEpoch: $block->ledgerEpoch,
            sequence: $block->sequence,
            prevBlockHash: $block->prevBlockHash,
            createdAt: $block->createdAt,
            trustDirectoryCheckpointRef: $block->trustDirectoryCheckpointRef,
            policyBundleHash: $block->policyBundleHash,
            transactionsRoot: $block->transactionsRoot,
            transactions: [$this->authorizedTx(Action::AccountOpen, 'rani', 0)],
        );

        // Signature-nya MASIH SAH — yang ditukar body, bukan header. Yang
        // menangkapnya cuma komitmen root.
        $this->assertTrue($ditukar->signatureValidFor($sig, $this->issuerPubkey()));
        $this->assertContains(4, $this->report($ditukar, $sig)->failedNumbers());
    }

    public function test_rule_05_intent_tidak_ada_sama_sekali(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);

        unset($this->views->intents[$tx->intentRef]);

        // #8 ikut gagal, dan itu benar: cermin `subject_*` tak bisa dicocokkan
        // ke intent yang tidak ada. Dituliskan apa adanya daripada dilonggarkan
        // jadi "termasuk #5" — himpunan yang persis inilah yang memerah kalau
        // salah satunya berhenti bekerja.
        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([5, 8], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_05_intent_kedaluwarsa_saat_diterima(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(
            Action::Transfer,
            'budi',
            1,
            [$this->debit('budi', 1_000)],
            [$this->credit('rani', 1_000)],
            validUntil: 1_000,
        );

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([5], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_06_binding_yang_sudah_retired(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);

        $lama = $this->views->bindings['binding_budi'];
        $this->views->bindings['binding_budi'] = new WalletBindingCert(
            bindingId: $lama->bindingId,
            poolId: $lama->poolId,
            memberId: $lama->memberId,
            accountId: $lama->accountId,
            walletMasterPubkey: $lama->walletMasterPubkey,
            activeSpendPubkey: $lama->activeSpendPubkey,
            transportEndpointIds: $lama->transportEndpointIds,
            walletLabel: $lama->walletLabel,
            keyVersion: $lama->keyVersion,
            recoveryPolicyRef: $lama->recoveryPolicyRef,
            status: WalletBindingCert::STATUS_RETIRED,
        );

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([6], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_06_account_id_bukan_turunan_master_pubkey(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);

        $lama = $this->views->bindings['binding_budi'];
        $this->views->bindings['binding_budi'] = new WalletBindingCert(
            bindingId: $lama->bindingId,
            poolId: $lama->poolId,
            memberId: $lama->memberId,
            accountId: $lama->accountId,
            // Master pubkey ditukar sementara account_id tetap: bentuk yang
            // persis dilarang invariant "account_id ≡ hash(master pubkey)".
            walletMasterPubkey: $this->keypair(777)['public_hex'],
            activeSpendPubkey: $lama->activeSpendPubkey,
            transportEndpointIds: $lama->transportEndpointIds,
            walletLabel: $lama->walletLabel,
            keyVersion: $lama->keyVersion,
            recoveryPolicyRef: $lama->recoveryPolicyRef,
            status: $lama->status,
        );

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([6], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_07_penerima_tak_punya_binding(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);

        unset($this->views->bindings['binding_rani']);

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([7], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_07_berlaku_juga_untuk_baris_fee(): void
    {
        $state = $this->openedState('budi', 'rani', 'dlabs');
        $tx = $this->authorizedTx(
            Action::Transfer,
            'budi',
            1,
            [$this->debit('budi', 1_100)],
            [$this->credit('rani', 1_000), $this->credit('dlabs', 100, CreditRole::AssetNetworkFee)],
        );

        // Baris fee juga account milik seseorang. Kalau dikecualikan, ia jadi
        // tujuan yang tak pernah diperiksa siapa pemiliknya.
        unset($this->views->bindings['binding_dlabs']);

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([7], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_08_cermin_account_seq_tidak_cocok_intent(): void
    {
        $state = $this->openedState('budi', 'rani');

        // Intent ditandatangani untuk seq 1, transaksi mengklaim seq 1 juga,
        // tapi cerminnya diubah issuer jadi tidak cocok isi intent.
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);
        $signed = $this->views->intents[$tx->intentRef];
        $intent = $signed->intent;

        $intentSeqLain = new TransactionIntent(
            intentId: $intent->intentId,
            action: $intent->action,
            memberId: $intent->memberId,
            accountId: $intent->accountId,
            walletBindingRef: $intent->walletBindingRef,
            accountSeq: 42,
            issuerId: $intent->issuerId,
            assetSpecId: $intent->assetSpecId,
            validUntil: $intent->validUntil,
            expectedLedgerCheckpoint: $intent->expectedLedgerCheckpoint,
            policyBundleHash: $intent->policyBundleHash,
            payloadBody: $intent->payloadBody,
            holderSpendPubkey: $intent->holderSpendPubkey,
            pluginIntegrityRef: $intent->pluginIntegrityRef,
        );

        $this->views->intents[$tx->intentRef] = new SignedIntent(
            $intentSeqLain,
            $intentSeqLain->signWith($this->holders['budi']['spend_seed']),
        );

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([8], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_09_transfer_timpang(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_001)]);

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([9], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_11_fee_gram_dan_fiat_sekaligus_ditolak(): void
    {
        $state = $this->openedState('budi', 'rani', 'dlabs');
        $tx = $this->authorizedTx(
            Action::Transfer,
            'budi',
            1,
            [$this->debit('budi', 1_100)],
            [$this->credit('rani', 1_000), $this->credit('dlabs', 100, CreditRole::AssetNetworkFee)],
        );

        // Mode fiat + credit fee gram = fee DLabs yang sama ditagih dua kali.
        $this->views->policies[$this->policyHash] = SettlementCommit::MODE_FIAT_ISSUER_BATCH;

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([11], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_11_policy_bundle_tak_tersedia(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);

        $this->views->policies = [];

        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);
        $this->assertSame([11], $this->report($block, $sig, null, $state)->failedNumbers());
    }

    public function test_rule_12_dua_transaksi_berintent_sama_di_satu_block(): void
    {
        $state = $this->openedState('budi', 'rani');
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 1_000)], [$this->credit('rani', 1_000)]);

        // State belum pernah melihat intent ini — yang menangkapnya harus
        // pemeriksaan DI DALAM block.
        // #8 ikut gagal karena transaksi kedua mengulang `account_seq` yang
        // sama — dua penjaga berbeda yang kebetulan menangkap bentuk yang sama.
        [$block, $sig] = $this->signedBlock(1, [$tx, $tx], $this->genesis);
        $this->assertSame([8, 12], $this->report($block, $sig, null, $state)->failedNumbers());
    }
}
