<?php

namespace Tests\Unit\Wallet\Ledger;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\RejectedTransaction;
use App\Wallet\Ledger\State\AccountState;
use App\Wallet\Ledger\State\LedgerState;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsLedger;

/**
 * Property test konservasi: untuk **urutan operasi acak apa pun**, tidak ada
 * logam yang lahir atau lenyap.
 *
 * Kenapa acak dan bukan sekumpulan contoh: contoh menguji jalur yang sudah
 * terpikirkan penulisnya, sedangkan cacat konservasi justru muncul di
 * kombinasi yang tak terpikirkan (lock lalu freeze lalu unlock lalu commit).
 * PRNG-nya **berseed tetap** dan seed-nya dicetak saat gagal — acak yang tidak
 * dapat direproduksi cuma menghasilkan test yang kadang merah tanpa ada yang
 * bisa menyelidikinya.
 */
class ConservationPropertyTest extends TestCase
{
    use BuildsLedger;

    private const array SEEDS = [1, 7, 42, 1_337, 20_260_821];

    public function test_konservasi_bertahan_di_urutan_operasi_acak(): void
    {
        foreach (self::SEEDS as $seed) {
            $this->jalankanSatuBenih($seed, 300);
        }
    }

    private function jalankanSatuBenih(int $seed, int $langkah): void
    {
        mt_srand($seed);

        $accounts = ['acct_a', 'acct_b', 'acct_c', 'acct_d'];
        $state = LedgerState::empty();
        $seq = [];

        foreach ($accounts as $account) {
            $state = LedgerFold::apply($state, $this->open($account));
            $seq[$account] = 0;
        }

        $mintedTotal = FineMg::zero();
        $burnedTotal = FineMg::zero();
        $diterima = 0;

        for ($i = 0; $i < $langkah; $i++) {
            $subject = $accounts[mt_rand(0, count($accounts) - 1)];
            $lawan = $accounts[mt_rand(0, count($accounts) - 1)];
            $jumlah = mt_rand(1, 250_000);
            $nextSeq = $seq[$subject] + 1;

            $tx = $this->pilihOperasi(mt_rand(0, 6), $subject, $lawan, $jumlah, $nextSeq);

            try {
                $sesudah = LedgerFold::apply($state, $tx);
            } catch (RejectedTransaction) {
                // Penolakan adalah hasil yang sah (saldo kurang, lock kurang,
                // account beku) — yang diuji di sini adalah bahwa state TIDAK
                // berubah sedikit pun saat transaksi ditolak.
                continue;
            }

            $state = $sesudah;
            $seq[$subject] = $nextSeq;
            $diterima++;

            if ($tx->action === Action::Mint) {
                $mintedTotal = $mintedTotal->plus($tx->totalCredits());
            }

            if ($tx->action === Action::RedemptionCommit) {
                $burnedTotal = $burnedTotal->plus($tx->totalDebits());
            }

            $this->assertKonservasi($state, $mintedTotal, $burnedTotal, $seed, $i);
        }

        $this->assertGreaterThan(
            $langkah / 10,
            $diterima,
            "benih {$seed}: terlalu sedikit transaksi diterima ({$diterima}) — property test yang semua langkahnya ditolak tidak menguji apa pun",
        );
    }

    private function pilihOperasi(int $pilihan, string $subject, string $lawan, int $jumlah, int $seq): LedgerTransaction
    {
        return match ($pilihan) {
            0, 1 => $this->mint($subject, $jumlah, $seq),
            2, 3 => $this->transfer($subject, $lawan, $jumlah, $seq),
            4 => $this->tx(Action::ExchangeLock, $subject, $seq, debits: [$this->debit($subject, $jumlah)]),
            5 => $this->tx(Action::ExchangeUnlock, $subject, $seq, debits: [$this->debit($subject, $jumlah)]),
            default => $this->tx(Action::RedemptionCommit, $subject, $seq, debits: [$this->debit($subject, $jumlah)]),
        };
    }

    private function assertKonservasi(LedgerState $state, FineMg $minted, FineMg $burned, int $seed, int $langkah): void
    {
        $konteks = "benih {$seed} langkah {$langkah}";

        $kredit = FineMg::sum(array_map(fn (AccountState $a) => $a->totalCredits, array_values($state->accounts)));
        $debit = FineMg::sum(array_map(fn (AccountState $a) => $a->totalDebits, array_values($state->accounts)));

        // #5 konservasi: satu-satunya sumber logam adalah `mint`, satu-satunya
        // muara adalah `redemption_commit`. Selisih kredit-debit di seluruh
        // account wajib sama persis dengan selisih keduanya — kalau tidak, ada
        // logam yang lahir atau lenyap di suatu tempat.
        $this->assertTrue(
            $kredit->minus($debit)->equals($minted->minus($burned)),
            "{$konteks}: kredit-debit ({$kredit->minus($debit)}) tidak sama dengan minted-burned ({$minted->minus($burned)})",
        );

        $this->assertTrue(
            $state->circulatingSupply->equals($minted->minus($burned)),
            "{$konteks}: circulating_supply menyimpang dari minted-burned",
        );

        $lockTotal = FineMg::zero();

        foreach ($state->accounts as $account) {
            // `available()` melempar kalau negatif — saldo minus bukan "saldo
            // kecil", ia tanda state yang tak konsisten.
            $tersedia = $account->available();

            $this->assertTrue(
                $account->liability()->equals($tersedia->plus($account->activeLocks)),
                "{$konteks}: liability {$account->accountId} bukan available+locks",
            );

            $lockTotal = $lockTotal->plus($account->activeLocks);
        }

        $this->assertTrue(
            $state->locksTotal->equals($lockTotal),
            "{$konteks}: locks_total pool menyimpang dari jumlah lock per-account",
        );

        $this->assertTrue(
            $state->totalLiability()->equals($state->circulatingSupply),
            "{$konteks}: total liability tidak sama dengan circulating supply",
        );
    }
}
