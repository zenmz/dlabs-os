<?php

namespace Tests\Unit\Wallet\Ledger\Validation;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\State\LedgerState;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsValidationScenario;

/**
 * Action siklus hidup (`account_open`, `key_rotate`, `account_freeze`,
 * `account_unfreeze`) tidak diotorisasi `TransactionIntent` — dan **tidak
 * mungkin** diotorisasi olehnya: saat `account_open` dibuat, account-nya belum
 * ada, jadi belum ada spend key terdaftar yang bisa menandatangani intent.
 *
 * **Ini temuan F3, bukan keputusan desain baru.** Sampai F1b hal ini tak
 * terlihat karena setiap test menyuntikkan intent untuk SETIAP transaksi. Baru
 * ketika ada node kedua yang memverifikasi block sungguhan — replika yang tak
 * punya registry intent sama sekali — ketahuan bahwa aturan #5 dan #8 menuntut
 * objek yang menurut desainnya memang tak ada, sehingga **tak satu pun block
 * registrasi bisa direplikasi**.
 *
 * Kelonggarannya berbahaya kalau berhenti di situ, jadi ia dipagari: aksi tanpa
 * intent WAJIB tidak membawa debit maupun kredit. Kalau boleh, ia jadi pintu
 * memindahkan nilai tanpa otorisasi holder — dan pintu itu justru ada di jalur
 * yang paling jarang diperiksa orang.
 */
class LifecycleAuthorizationTest extends TestCase
{
    use BuildsValidationScenario;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootScenario();
    }

    public function test_account_open_tanpa_intent_diterima(): void
    {
        [$block, $sig] = $this->signedBlock(0, [$this->lifecycleTx(Action::AccountOpen, 'budi', 0)]);

        $report = $this->validator()->validateBlock($block, null, LedgerState::empty(), $this->issuerPubkey(), $sig);

        $this->assertSame([], $report->failedNumbers(), 'block registrasi tertolak: '.$report->summary());
    }

    public function test_freeze_tanpa_intent_diterima_di_atas_account_yang_sudah_terbuka(): void
    {
        [$genesis] = $this->signedBlock(0, [$this->lifecycleTx(Action::AccountOpen, 'budi', 0)]);
        $state = LedgerFold::foldBlocks([$genesis]);

        [$block, $sig] = $this->signedBlock(1, [$this->lifecycleTx(Action::AccountFreeze, 'budi', 1)], $genesis);

        $report = $this->validator()->validateBlock($block, $genesis, $state, $this->issuerPubkey(), $sig);

        $this->assertSame([], $report->failedNumbers(), $report->summary());
    }

    public function test_aksi_tanpa_intent_yang_membawa_nilai_ditolak_aturan_5(): void
    {
        $holder = $this->holders['budi'];

        // Bentuk serangannya persis: `account_open` yang "kebetulan" juga
        // mengkredit sejumlah logam ke dirinya sendiri. Tak ada holder yang
        // pernah menandatangani apa pun untuk ini.
        $tx = new LedgerTransaction(
            intentRef: 'walletreg:penyusup',
            action: Action::AccountOpen,
            subjectAccountId: $holder['account_id'],
            subjectMemberId: $holder['member_id'],
            subjectBindingRef: $holder['binding_ref'],
            accountSeq: 0,
            debits: [],
            credits: [new Credit($holder['member_id'], $holder['account_id'], $holder['binding_ref'], FineMg::of(1_000_000), CreditRole::Recipient)],
            policyBundleHash: $this->policyHash,
            acceptedAt: 1_767_400_000,
            issuerSequence: 0,
        );

        [$block, $sig] = $this->signedBlock(0, [$tx]);

        $report = $this->validator()->validateBlock($block, null, LedgerState::empty(), $this->issuerPubkey(), $sig);

        $this->assertContains(5, $report->failedNumbers(), $report->summary());
    }

    public function test_transfer_tetap_wajib_punya_intent(): void
    {
        [$genesis] = $this->signedBlock(0, [$this->lifecycleTx(Action::AccountOpen, 'budi', 0)]);
        $state = LedgerFold::foldBlocks([$genesis]);

        $holder = $this->holders['budi'];

        $tx = new LedgerTransaction(
            intentRef: 'intent_yang_tak_ada',
            action: Action::Transfer,
            subjectAccountId: $holder['account_id'],
            subjectMemberId: $holder['member_id'],
            subjectBindingRef: $holder['binding_ref'],
            accountSeq: 1,
            debits: [],
            credits: [],
            policyBundleHash: $this->policyHash,
            acceptedAt: 1_767_400_100,
            issuerSequence: 1,
        );

        [$block, $sig] = $this->signedBlock(1, [$tx], $genesis);

        // Kelonggaran di atas TIDAK boleh merembet: kalau ia merembet, aturan #5
        // berhenti berlaku untuk satu-satunya action yang benar-benar
        // memindahkan saldo antar-orang.
        $this->assertContains(5, $this->validator()->validateBlock($block, $genesis, $state, $this->issuerPubkey(), $sig)->failedNumbers());
    }

    /** Transaksi siklus hidup APA ADANYA: tanpa intent, tanpa nilai. */
    private function lifecycleTx(Action $action, string $holderName, int $accountSeq): LedgerTransaction
    {
        $holder = $this->holders[$holderName];

        return new LedgerTransaction(
            intentRef: $action->value.':'.$holderName.':'.$accountSeq,
            action: $action,
            subjectAccountId: $holder['account_id'],
            subjectMemberId: $holder['member_id'],
            subjectBindingRef: $holder['binding_ref'],
            accountSeq: $accountSeq,
            debits: [],
            credits: [],
            policyBundleHash: $this->policyHash,
            acceptedAt: 1_767_400_000 + $accountSeq,
            issuerSequence: $accountSeq,
        );
    }
}
