<?php

namespace Tests\Unit\Wallet\Ledger\Validation;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Ledger\Validation\ValidationReport;
use App\Wallet\Reserve\CustodyStatus;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsValidationScenario;

/**
 * Property test rantai reserve — invariant #2:
 * `eligible_reserve >= allocated >= total_liability`.
 *
 * Melengkapi `ConservationPropertyTest` yang menutup sisi ledger (kredit−debit =
 * minted−burned). Keduanya perlu, dan tak saling menggantikan: konservasi
 * menjamin tak ada logam yang lahir DI DALAM ledger, rantai reserve menjamin
 * setiap logam yang lahir punya padanan fisik di vault. Ledger bisa sempurna
 * konservatif sambil seluruh saldonya tak berbacking sama sekali.
 *
 * Mint acak yang menembus sisa allocation **wajib ditolak aturan #10** — bukan
 * dilewati diam-diam. Kalau langkah yang seharusnya ditolak justru diterima,
 * property inilah yang memerah.
 */
class ReserveChainPropertyTest extends TestCase
{
    use BuildsValidationScenario;

    private const array SEEDS = [3, 19, 101, 2_026];

    private const int LOT_FINE_MG = 5_000_000;

    private const int ALLOCATED = 3_000_000;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootScenario();
    }

    public function test_rantai_reserve_bertahan_di_urutan_mint_redemption_acak(): void
    {
        foreach (self::SEEDS as $seed) {
            $this->jalankanSatuBenih($seed, 120);
        }
    }

    private function jalankanSatuBenih(int $seed, int $langkah): void
    {
        mt_srand($seed);
        $this->views->intents = [];
        $this->intentCounterReset();

        [$genesis] = $this->signedBlock(0, [
            $this->authorizedTx(Action::AccountOpen, 'budi', 0),
            $this->authorizedTx(Action::AccountOpen, 'dlabs', 0),
        ]);
        $state = LedgerFold::foldBlocks([$genesis]);

        $issuedLiability = 0;
        $seq = 1;
        $prev = $genesis;
        $ditolakKarena10 = 0;
        $diterima = 0;

        for ($i = 0; $i < $langkah; $i++) {
            // Condong ke mint (2:1). Dengan peluang seimbang, liability
            // berjalan acak di sekitar nol dan cap 3.000.000 nyaris tak pernah
            // tersentuh — property-nya lulus tanpa pernah menguji batas yang
            // justru jadi pokoknya. Kecondongan ini yang membuat penjaga
            // "$ditolakKarena10 > 0" di bawah bisa dipenuhi tiap benih.
            $mint = mt_rand(0, 2) !== 0;
            $jumlah = mt_rand(1, 900_000);

            $this->allocation('allocation_a_17', self::ALLOCATED, $issuedLiability);

            if ($mint) {
                $this->mintAuthorization('mintauth_1', 'allocation_a_17', $jumlah, [
                    ['account_id' => $this->holders['budi']['account_id'], 'role' => 'recipient', 'fine_mg' => FineMg::of($jumlah)],
                ]);

                $tx = $this->authorizedTx(
                    Action::Mint,
                    'budi',
                    $seq,
                    credits: [$this->creditOf('budi', $jumlah)],
                    reserveEffect: ['allocation_id' => 'allocation_a_17', 'mint_authorization_id' => 'mintauth_1'],
                );
            } else {
                $tersedia = $state->account($this->holders['budi']['account_id'])->available()->toInt();

                if ($tersedia === 0) {
                    continue;
                }

                $jumlah = min($jumlah, $tersedia);

                // Lock dulu, baru commit — `redemption_commit` hanya boleh
                // melepas yang memang sudah dikunci.
                $lock = $this->authorizedTx(Action::RedemptionLock, 'budi', $seq, debits: [$this->debitOf('budi', $jumlah)]);
                [$blockLock, $sigLock] = $this->signedBlock($seq, [$lock], $prev);

                if (! $this->laporan($blockLock, $prev, $state, $sigLock)->isAcceptable()) {
                    continue;
                }

                $state = LedgerFold::apply($state, $lock);
                $prev = $blockLock;
                $seq++;

                $tx = $this->authorizedTx(
                    Action::RedemptionCommit,
                    'budi',
                    $seq,
                    debits: [$this->debitOf('budi', $jumlah)],
                    reserveEffect: ['allocation_id' => 'allocation_a_17'],
                );
            }

            [$block, $sig] = $this->signedBlock($seq, [$tx], $prev);
            $report = $this->laporan($block, $prev, $state, $sig);

            $sisa = self::ALLOCATED - $issuedLiability;

            if ($mint && $jumlah > $sisa) {
                // Yang seharusnya ditolak WAJIB ditolak, dan oleh aturan yang
                // benar. "Kebetulan tidak terjadi" bukan penjagaan.
                $this->assertContains(10, $report->failedNumbers(), "benih {$seed} langkah {$i}: mint {$jumlah} > sisa {$sisa} tapi lolos");
                $ditolakKarena10++;

                continue;
            }

            $this->assertSame([], $report->failedNumbers(), "benih {$seed} langkah {$i}: ditolak padahal sah — ".$report->summary());

            $state = LedgerFold::apply($state, $tx);
            $prev = $block;
            $seq++;
            $diterima++;

            $issuedLiability += $mint ? $jumlah : -$jumlah;

            $this->assertRantaiReserve($state, $issuedLiability, $seed, $i);
        }

        $this->assertGreaterThan(0, $diterima, "benih {$seed}: nol transaksi diterima");
        $this->assertGreaterThan(0, $ditolakKarena10, "benih {$seed}: cap allocation tak pernah tersentuh — property-nya tak menguji apa pun");
    }

    private function assertRantaiReserve(LedgerState $state, int $issuedLiability, int $seed, int $langkah): void
    {
        $konteks = "benih {$seed} langkah {$langkah}";
        $eligible = FineMg::of(self::LOT_FINE_MG);
        $allocated = FineMg::of(self::ALLOCATED);
        $liability = $state->totalLiability();

        $this->assertTrue(
            CustodyStatus::Eligible->countsAsEligibleReserve(),
            'lot penopang wajib berstatus eligible; bonded tak boleh terhitung',
        );

        // eligible >= allocated >= liability, dirantai penuh.
        $this->assertTrue($eligible->atLeast($allocated), "{$konteks}: alokasi melebihi lot yang eligible");
        $this->assertTrue($allocated->atLeast($liability), "{$konteks}: liability {$liability} melebihi allocated {$allocated}");

        // Pembukuan allocation harus cocok dengan state ledger — dua sisi yang
        // dihitung terpisah, jadi selisihnya berarti salah satunya bohong.
        $this->assertSame(
            $issuedLiability,
            $liability->toInt(),
            "{$konteks}: issued_liability allocation menyimpang dari total liability ledger",
        );
    }

    private function laporan(PoolBlock $block, ?PoolBlock $prev, LedgerState $state, string $sig): ValidationReport
    {
        return $this->validator()->validateBlock($block, $prev, $state, $this->issuerPubkey(), $sig);
    }

    private function creditOf(string $name, int $mg): Credit
    {
        $h = $this->holders[$name];

        return new Credit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($mg), CreditRole::Recipient);
    }

    private function debitOf(string $name, int $mg): Debit
    {
        $h = $this->holders[$name];

        return new Debit($h['member_id'], $h['account_id'], $h['binding_ref'], FineMg::of($mg));
    }
}
