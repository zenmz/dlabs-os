<?php

namespace Tests\Unit\Wallet\Ledger\Validation;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\State\LedgerState;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsValidationScenario;

/**
 * Aturan #10 — mint hanya dari `ReserveAllocation` yang belum terpakai.
 *
 * Ini pasangan invariant #3 di sisi supply: kalau #5 mencegah issuer memindahkan
 * logam orang, #10 mencegah issuer **menciptakan** logam yang tak ada di vault.
 * Keduanya tak saling menggantikan.
 */
class MintReserveEffectTest extends TestCase
{
    use BuildsValidationScenario;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootScenario();
    }

    private ?PoolBlock $genesis = null;

    private function opened(): LedgerState
    {
        [$this->genesis] = $this->signedBlock(0, [
            $this->authorizedTx(Action::AccountOpen, 'budi', 0),
            $this->authorizedTx(Action::AccountOpen, 'dlabs', 0),
        ]);

        return LedgerFold::foldBlocks([$this->genesis]);
    }

    private function credit(string $name, int $mg, CreditRole $role = CreditRole::Recipient): Credit
    {
        $h = $this->holders[$name];

        return new Credit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($mg), $role);
    }

    private function mintTx(int $amount, string $allocationId = 'allocation_a_17', string $authId = 'mintauth_1'): LedgerTransaction
    {
        return $this->authorizedTx(
            Action::Mint,
            'budi',
            1,
            credits: [$this->credit('budi', $amount)],
            reserveEffect: ['allocation_id' => $allocationId, 'mint_authorization_id' => $authId],
        );
    }

    private function failedNumbers(LedgerTransaction $tx, LedgerState $state): array
    {
        [$block, $sig] = $this->signedBlock(1, [$tx], $this->genesis);

        return $this->validator()
            ->validateBlock($block, $this->genesis, $state, $this->issuerPubkey(), $sig)
            ->failedNumbers();
    }

    public function test_mint_dalam_sisa_allocation_diterima(): void
    {
        $state = $this->opened();
        $this->allocation('allocation_a_17', allocated: 10_000, issuedLiability: 6_000);
        $this->mintAuthorization('mintauth_1', 'allocation_a_17', 4_000, [
            ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of(4_000)],
        ]);

        $this->assertSame([], $this->failedNumbers($this->mintTx(4_000), $state));
    }

    public function test_mint_melebihi_sisa_allocation_ditolak(): void
    {
        $state = $this->opened();
        $this->allocation('allocation_a_17', allocated: 10_000, issuedLiability: 6_000);
        $this->mintAuthorization('mintauth_1', 'allocation_a_17', 4_001, [
            ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of(4_001)],
        ]);

        // Sisa 4.000; satu miligram di atasnya sudah logam yang tak ada.
        $this->assertContains(10, $this->failedNumbers($this->mintTx(4_001), $state));
    }

    public function test_active_lock_ikut_mengurangi_sisa(): void
    {
        $state = $this->opened();
        $this->allocation('allocation_a_17', allocated: 10_000, issuedLiability: 6_000, activeLock: 1_000);
        $this->mintAuthorization('mintauth_1', 'allocation_a_17', 3_500, [
            ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of(3_500)],
        ]);

        // Logam yang sedang dikunci exchange/redemption bukan ruang mint —
        // kalau ia diabaikan, backing yang sama dipakai dua kali.
        $this->assertContains(10, $this->failedNumbers($this->mintTx(3_500), $state));
    }

    public function test_mint_tanpa_reserve_effect_ditolak(): void
    {
        $state = $this->opened();
        $tx = $this->authorizedTx(Action::Mint, 'budi', 1, credits: [$this->credit('budi', 1_000)]);

        $this->assertContains(10, $this->failedNumbers($tx, $state));
    }

    public function test_otorisasi_milik_allocation_lain_ditolak(): void
    {
        $state = $this->opened();
        $this->allocation('allocation_a_17', allocated: 10_000);
        $this->allocation('allocation_b_09', allocated: 10_000);
        $this->mintAuthorization('mintauth_lain', 'allocation_b_09', 1_000, [
            ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of(1_000)],
        ]);

        // Satu otorisasi sah tidak boleh bisa menguras allocation mana pun.
        $this->assertContains(10, $this->failedNumbers($this->mintTx(1_000, authId: 'mintauth_lain'), $state));
    }

    public function test_jumlah_mint_yang_tak_cocok_otorisasinya_ditolak(): void
    {
        $state = $this->opened();
        $this->allocation('allocation_a_17', allocated: 10_000);
        $this->mintAuthorization('mintauth_1', 'allocation_a_17', 1_000, [
            ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of(1_000)],
        ]);

        $this->assertContains(10, $this->failedNumbers($this->mintTx(2_000), $state));
    }

    public function test_fee_gram_ikut_terhitung_dalam_kenaikan_liability(): void
    {
        $state = $this->opened();
        $this->allocation('allocation_a_17', allocated: 10_000);
        $this->mintAuthorization('mintauth_1', 'allocation_a_17', 5_000, [
            ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of(4_950)],
            ['account_id' => $this->holders['dlabs']['account_id'], 'role' => 'asset_network_fee', 'fine_mg' => FineMg::of(50)],
        ]);

        $tx = $this->authorizedTx(
            Action::Mint,
            'budi',
            1,
            credits: [
                $this->credit('budi', 4_950),
                $this->credit('dlabs', 50, CreditRole::AssetNetworkFee),
            ],
            reserveEffect: ['allocation_id' => 'allocation_a_17', 'mint_authorization_id' => 'mintauth_1'],
        );

        $this->assertSame([], $this->failedNumbers($tx, $state));
    }

    public function test_allocation_yang_tak_dikenal_ditolak(): void
    {
        $state = $this->opened();
        $this->mintAuthorization('mintauth_1', 'allocation_hantu', 1_000, []);

        $this->assertContains(10, $this->failedNumbers($this->mintTx(1_000, allocationId: 'allocation_hantu'), $state));
    }
}
