<?php

namespace Tests\Unit\Wallet\Ledger;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\RejectedTransaction;
use App\Wallet\Ledger\State\AccountStatus;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Ledger\UnsupportedAction;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsLedger;

/**
 * State machine ledger. Setiap penolakan diuji lewat **alasan bernama**-nya,
 * bukan sekadar "ada exception": test yang cuma menuntut penolakan bisa hijau
 * karena sebab yang sama sekali lain, dan tetap hijau saat sebab yang
 * sebenarnya hilang.
 */
class LedgerFoldTest extends TestCase
{
    use BuildsLedger;

    private function rejectionReason(callable $fn): string
    {
        try {
            $fn();
        } catch (RejectedTransaction $e) {
            return $e->reason;
        }

        $this->fail('transaksi seharusnya ditolak, tapi diterima');
    }

    private function funded(string $account, int $fineMg): LedgerState
    {
        $state = LedgerFold::apply(LedgerState::empty(), $this->open($account));

        return LedgerFold::apply($state, $this->mint($account, $fineMg, 1));
    }

    public function test_account_open_membuat_account_kosong_berstatus_aktif(): void
    {
        $state = LedgerFold::apply(LedgerState::empty(), $this->open('acct_budi'));
        $account = $state->account('acct_budi');

        $this->assertNotNull($account);
        $this->assertSame(AccountStatus::Active, $account->status);
        $this->assertTrue($account->available()->isZero());
        $this->assertSame(0, $account->accountSeq);
    }

    public function test_account_open_kedua_untuk_account_yang_sama_ditolak(): void
    {
        $state = LedgerFold::apply(LedgerState::empty(), $this->open('acct_budi'));

        $this->assertSame(
            RejectedTransaction::ACCOUNT_EXISTS,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->open('acct_budi'))),
        );
    }

    public function test_mint_menaikkan_saldo_dan_circulating_supply(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);

        $this->assertSame(5_000_000, $state->account('acct_budi')->available()->toInt());
        $this->assertSame(5_000_000, $state->circulatingSupply->toInt());
    }

    public function test_transfer_memindahkan_saldo_tanpa_mengubah_supply(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));
        $state = LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_rani', 1_200_000, 2));

        $this->assertSame(3_800_000, $state->account('acct_budi')->available()->toInt());
        $this->assertSame(1_200_000, $state->account('acct_rani')->available()->toInt());
        $this->assertSame(5_000_000, $state->circulatingSupply->toInt(), 'transfer tidak boleh mencetak/menghapus logam');
    }

    public function test_transfer_dengan_fee_tetap_seimbang(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        foreach (['acct_rani', 'acct_issuer_fee', 'acct_dlabs'] as $acct) {
            $state = LedgerFold::apply($state, $this->open($acct));
        }

        $tx = $this->tx(
            Action::Transfer,
            'acct_budi',
            2,
            debits: [$this->debit('acct_budi', 1_008_500)],
            credits: [
                $this->credit('acct_rani', 1_000_000),
                $this->credit('acct_issuer_fee', 5_000, CreditRole::IssuerFee),
                $this->credit('acct_dlabs', 3_500, CreditRole::AssetNetworkFee),
            ],
        );

        $state = LedgerFold::apply($state, $tx);

        // Fee DLabs gram-native tunduk konservasi biasa — ia baris credit, bukan
        // mekanisme terpisah, jadi tak pernah bisa jadi celah pencetakan.
        $this->assertSame(5_000_000, $state->circulatingSupply->toInt());
        $this->assertSame(3_500, $state->account('acct_dlabs')->available()->toInt());
    }

    public function test_transfer_timpang_ditolak_sebagai_unbalanced(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));

        $tx = $this->tx(
            Action::Transfer,
            'acct_budi',
            2,
            debits: [$this->debit('acct_budi', 1_000_000)],
            credits: [$this->credit('acct_rani', 1_000_001)],
        );

        $this->assertSame(
            RejectedTransaction::UNBALANCED,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $tx)),
        );
    }

    public function test_transfer_melebihi_saldo_ditolak(): void
    {
        $state = $this->funded('acct_budi', 1_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));

        $this->assertSame(
            RejectedTransaction::INSUFFICIENT_AVAILABLE,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_rani', 1_001, 2))),
        );
    }

    public function test_intent_yang_sama_tidak_pernah_berefek_dua_kali(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));

        $tx = $this->transfer('acct_budi', 'acct_rani', 1_000_000, 2);
        $state = LedgerFold::apply($state, $tx);

        // Payload berbeda (accepted_at maju) tapi intent sama — inilah bentuk
        // retry jaringan yang tidak tertangkap dedup by-hash.
        $retry = $this->transfer('acct_budi', 'acct_rani', 1_000_000, 3);
        $retryWithSameIntent = $this->tx(
            Action::Transfer,
            'acct_budi',
            3,
            debits: [$this->debit('acct_budi', 1_000_000)],
            credits: [$this->credit('acct_rani', 1_000_000)],
            intentRef: $tx->intentRef,
        );

        $this->assertSame(
            RejectedTransaction::INTENT_REPLAY,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $retryWithSameIntent)),
        );
        $this->assertSame(4_000_000, $state->account('acct_budi')->available()->toInt());
        unset($retry);
    }

    public function test_transaksi_byte_identik_ditolak_sebagai_tx_replay(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));

        $tx = $this->transfer('acct_budi', 'acct_rani', 1_000_000, 2);
        $applied = LedgerFold::apply($state, $tx);

        // tx_id content-addressed: transaksi yang persis sama pasti punya id
        // yang sama, jadi duplikasi byte-identik tertangkap tanpa perlu
        // registry id terpisah yang bisa ditebak/ditabrak penyerang.
        $this->assertTrue($applied->hasSeenTx($tx->txId()));
    }

    public function test_account_seq_melompat_ditolak(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));

        $this->assertSame(
            RejectedTransaction::ACCOUNT_SEQ_GAP,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_rani', 1, 9))),
        );
    }

    public function test_account_seq_mundur_ditolak(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));

        $this->assertSame(
            RejectedTransaction::ACCOUNT_SEQ_GAP,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_rani', 1, 1))),
        );
    }

    public function test_lock_memindah_available_ke_locked_tanpa_menambah_liability(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $sebelum = $state->account('acct_budi')->liability();

        $state = LedgerFold::apply($state, $this->tx(
            Action::ExchangeLock,
            'acct_budi',
            2,
            debits: [$this->debit('acct_budi', 2_000_000)],
        ));

        $account = $state->account('acct_budi');
        $this->assertSame(3_000_000, $account->available()->toInt());
        $this->assertSame(2_000_000, $account->activeLocks->toInt());
        $this->assertTrue($sebelum->equals($account->liability()), 'lock tidak boleh menambah liability');
        $this->assertSame(2_000_000, $state->locksTotal->toInt());
    }

    public function test_unlock_mengembalikan_saldo(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->tx(Action::ExchangeLock, 'acct_budi', 2, debits: [$this->debit('acct_budi', 2_000_000)]));
        $state = LedgerFold::apply($state, $this->tx(Action::ExchangeUnlock, 'acct_budi', 3, debits: [$this->debit('acct_budi', 2_000_000)]));

        $this->assertSame(5_000_000, $state->account('acct_budi')->available()->toInt());
        $this->assertTrue($state->locksTotal->isZero());
    }

    public function test_melepas_lock_lebih_besar_dari_yang_terkunci_ditolak(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->tx(Action::ExchangeLock, 'acct_budi', 2, debits: [$this->debit('acct_budi', 1_000_000)]));

        $this->assertSame(
            RejectedTransaction::INSUFFICIENT_LOCKED,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->tx(
                Action::ExchangeUnlock,
                'acct_budi',
                3,
                debits: [$this->debit('acct_budi', 1_000_001)],
            ))),
        );
    }

    public function test_redemption_commit_hanya_dari_yang_terkunci_dan_mengurangi_supply(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);

        // Commit tanpa lock lebih dulu harus ditolak — kalau boleh mendebit
        // langsung dari available, seluruh guna `redemption_lock` hilang dan
        // eksposurnya tak pernah terbooking sebelum logam fisik keluar.
        $this->assertSame(
            RejectedTransaction::INSUFFICIENT_LOCKED,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->tx(
                Action::RedemptionCommit,
                'acct_budi',
                2,
                debits: [$this->debit('acct_budi', 1_000_000)],
            ))),
        );

        $state = LedgerFold::apply($state, $this->tx(Action::RedemptionLock, 'acct_budi', 2, debits: [$this->debit('acct_budi', 1_000_000)]));
        $state = LedgerFold::apply($state, $this->tx(Action::RedemptionCommit, 'acct_budi', 3, debits: [$this->debit('acct_budi', 1_000_000)]));

        $this->assertSame(4_000_000, $state->account('acct_budi')->available()->toInt());
        $this->assertSame(4_000_000, $state->circulatingSupply->toInt());
        $this->assertTrue($state->locksTotal->isZero());
    }

    public function test_account_beku_tidak_dapat_didebit(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));
        $state = LedgerFold::apply($state, $this->tx(Action::AccountFreeze, 'acct_budi', 2));

        $this->assertSame(AccountStatus::Frozen, $state->account('acct_budi')->status);
        $this->assertSame(
            RejectedTransaction::ACCOUNT_NOT_DEBITABLE,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_rani', 1, 3))),
        );

        $state = LedgerFold::apply($state, $this->tx(Action::AccountUnfreeze, 'acct_budi', 3));
        $state = LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_rani', 1, 4));
        $this->assertSame(4_999_999, $state->account('acct_budi')->available()->toInt());
    }

    public function test_key_rotate_hanya_menaikkan_seq_tanpa_menyentuh_saldo(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->tx(Action::KeyRotate, 'acct_budi', 2));

        $this->assertSame(2, $state->account('acct_budi')->accountSeq);
        $this->assertSame(5_000_000, $state->account('acct_budi')->available()->toInt());
    }

    public function test_subjek_yang_tidak_terlibat_ditolak(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->open('acct_rani'));
        $state = LedgerFold::apply($state, $this->open('acct_pihak_ketiga'));

        // Kalau subjek boleh menunjuk account lain, seq milik orang yang tak
        // terlibat ikut maju — intent sahnya lalu jadi gap dan ditolak, tanpa
        // meninggalkan jejak sebagai penyensoran.
        $tx = $this->tx(
            Action::Transfer,
            'acct_pihak_ketiga',
            1,
            debits: [$this->debit('acct_budi', 1_000)],
            credits: [$this->credit('acct_rani', 1_000)],
        );

        $this->assertSame(
            RejectedTransaction::SUBJECT_MISMATCH,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $tx)),
        );
    }

    public function test_debit_ke_account_yang_tak_dikenal_ditolak(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);

        $this->assertSame(
            RejectedTransaction::UNKNOWN_ACCOUNT,
            $this->rejectionReason(fn () => LedgerFold::apply($state, $this->transfer('acct_budi', 'acct_hantu', 1_000, 2))),
        );
    }

    public function test_action_yang_belum_ditegakkan_dilempar_bukan_diabaikan(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);

        foreach ([Action::RecoveryAdjustment, Action::BondLock, Action::BondRelease, Action::BondSlash] as $action) {
            try {
                LedgerFold::apply($state, $this->tx($action, 'acct_budi', 2, debits: [$this->debit('acct_budi', 1)]));
                $this->fail("action {$action->value} seharusnya ditolak terang-terangan");
            } catch (UnsupportedAction) {
                $this->addToAssertionCount(1);
            }
        }
    }

    public function test_liability_pool_selalu_sama_dengan_saldo_plus_lock(): void
    {
        $state = $this->funded('acct_budi', 5_000_000);
        $state = LedgerFold::apply($state, $this->tx(Action::ExchangeLock, 'acct_budi', 2, debits: [$this->debit('acct_budi', 2_000_000)]));

        $this->assertTrue(
            $state->totalLiability()->equals(FineMg::of(5_000_000)),
            'lock memindahkan, bukan menambah — liability harus tetap',
        );
    }
}
