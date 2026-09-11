<?php

namespace Tests\Unit\Wallet\Ledger\Validation;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Ledger\Validation\SignedIntent;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsValidationScenario;

/**
 * Invariant #3 — "issuer tidak pernah boleh memindahkan saldo holder sepihak"
 * (05-design-invariants.md §3 Otorisasi).
 *
 * Ini janji paling inti di seluruh klaster DWallet, dan sampai aturan #5 ada, ia
 * tidak punya satu baris kode pun yang menegakkannya: `LedgerFold` menerima
 * transaksi apa pun yang bentuknya benar. File terpisah karena yang diuji di
 * sini bukan "sebuah aturan" melainkan sifat yang membuat seluruh desain ini
 * berarti — kalau issuer bisa mendebit, tidak ada gunanya sisanya benar.
 *
 * Ketiga bentuk di bawah semuanya menghasilkan transaksi yang **bentuknya
 * sempurna**: berimbang, ber-seq benar, ber-account yang ada. Tak satu pun
 * tertangkap fold.
 */
class IssuerCannotDebitTest extends TestCase
{
    use BuildsValidationScenario;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootScenario();
    }

    private ?PoolBlock $genesis = null;

    private function openedState(): LedgerState
    {
        [$this->genesis] = $this->signedBlock(0, [
            $this->authorizedTx(Action::AccountOpen, 'budi', 0),
            $this->authorizedTx(Action::AccountOpen, 'rani', 0),
        ]);

        return LedgerFold::foldBlocks([$this->genesis]);
    }

    private function debit(string $name, int $mg): Debit
    {
        $h = $this->holders[$name];

        return new Debit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($mg));
    }

    private function credit(string $name, int $mg): Credit
    {
        $h = $this->holders[$name];

        return new Credit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($mg), CreditRole::Recipient);
    }

    private function failedNumbers(LedgerTransaction $tx, LedgerState $state): array
    {
        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);

        return $this->validator()
            ->validateBlock($block, $this->genesis, $state, $this->issuerPubkey(), $sig)
            ->failedNumbers();
    }

    public function test_fold_sendirian_menerima_debit_tanpa_otorisasi(): void
    {
        // Bukti bahwa lapisan validasi ini memang diperlukan: state machine
        // dengan senang hati memindahkan saldo Budi ke Rani tanpa satu pun
        // tanda tangan Budi. Kalau suatu hari test ini gagal karena fold mulai
        // menolaknya, bagus — tapi itu perubahan yang harus disadari, bukan
        // ditemukan.
        $state = $this->openedState();
        $state = LedgerFold::apply($state, $this->authorizedTx(
            Action::Mint,
            'budi',
            1,
            credits: [$this->credit('budi', 5_000)],
        ));

        $tanpaOtorisasi = new LedgerTransaction(
            intentRef: 'intent_karangan_issuer',
            action: Action::Transfer,
            subjectAccountId: $this->holders['budi']['account_id'],
            subjectMemberId: $this->holders['budi']['member_id'],
            subjectBindingRef: $this->holders['budi']['binding_ref'],
            accountSeq: 2,
            debits: [$this->debit('budi', 5_000)],
            credits: [$this->credit('rani', 5_000)],
            policyBundleHash: $this->policyHash,
            acceptedAt: 1_767_400_900,
            issuerSequence: 2_000,
        );

        $sesudah = LedgerFold::apply($state, $tanpaOtorisasi);

        $this->assertTrue($sesudah->account($this->holders['budi']['account_id'])->available()->isZero());
        $this->assertSame(5_000, $sesudah->account($this->holders['rani']['account_id'])->available()->toInt());
    }

    public function test_debit_tanpa_intent_sama_sekali_ditolak_aturan_5(): void
    {
        $state = $this->openedState();

        $tx = new LedgerTransaction(
            intentRef: 'intent_karangan_issuer',
            action: Action::Transfer,
            subjectAccountId: $this->holders['budi']['account_id'],
            subjectMemberId: $this->holders['budi']['member_id'],
            subjectBindingRef: $this->holders['budi']['binding_ref'],
            accountSeq: 1,
            debits: [$this->debit('budi', 5_000)],
            credits: [$this->credit('rani', 5_000)],
            policyBundleHash: $this->policyHash,
            acceptedAt: 1_767_400_900,
            issuerSequence: 2_000,
        );

        $this->assertContains(5, $this->failedNumbers($tx, $state));
    }

    public function test_intent_yang_ditandatangani_kunci_issuer_ditolak_aturan_5(): void
    {
        $state = $this->openedState();

        // Issuer menyusun intent yang isinya benar SEMUA — account, seq, action,
        // masa berlaku — lalu menandatanganinya dengan kuncinya sendiri. Inilah
        // bentuk serangan yang paling mungkin terjadi sungguhan, karena
        // issuer-lah yang menyimpan registry intent.
        $tx = $this->authorizedTx(
            Action::Transfer,
            'budi',
            1,
            [$this->debit('budi', 5_000)],
            [$this->credit('rani', 5_000)],
            signWithSeed: $this->issuerSeed(),
        );

        $this->assertContains(5, $this->failedNumbers($tx, $state));
    }

    public function test_intent_sah_milik_orang_lain_dipakai_mendebit_korban_ditolak_aturan_5(): void
    {
        $state = $this->openedState();

        // Rani menandatangani intent-nya sendiri dengan sah. Issuer memakai
        // ulang intent itu untuk mendebit account Budi — signature-nya asli,
        // holdernya nyata, cuma bukan pemilik account yang didebit.
        $milikRani = $this->authorizedTx(Action::Transfer, 'rani', 1, [$this->debit('rani', 1)], [$this->credit('budi', 1)]);

        $dipakaiUlang = new LedgerTransaction(
            intentRef: $milikRani->intentRef,
            action: Action::Transfer,
            subjectAccountId: $this->holders['budi']['account_id'],
            subjectMemberId: $this->holders['budi']['member_id'],
            subjectBindingRef: $this->holders['budi']['binding_ref'],
            accountSeq: 1,
            debits: [$this->debit('budi', 5_000)],
            credits: [$this->credit('rani', 5_000)],
            policyBundleHash: $this->policyHash,
            acceptedAt: 1_767_400_900,
            issuerSequence: 2_000,
        );

        $this->assertContains(5, $this->failedNumbers($dipakaiUlang, $state));
    }

    public function test_intent_yang_signature_holdernya_ditukar_ditolak_aturan_5(): void
    {
        $state = $this->openedState();
        $tx = $this->authorizedTx(Action::Transfer, 'budi', 1, [$this->debit('budi', 5_000)], [$this->credit('rani', 5_000)]);

        // Isi intent utuh, cuma signature-nya diganti signature atas objek lain
        // yang juga sah — bentuk yang lolos kalau verifikasi cuma memeriksa
        // "ada signature yang formatnya benar".
        $signed = $this->views->intents[$tx->intentRef];
        $lain = $this->views->intents[array_key_first($this->views->intents)];
        $this->views->intents[$tx->intentRef] = new SignedIntent($signed->intent, $lain->holderSignature);

        $this->assertContains(5, $this->failedNumbers($tx, $state));
    }
}
