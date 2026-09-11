<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\State\AccountState;
use App\Wallet\Ledger\State\AccountStatus;
use App\Wallet\Ledger\State\LedgerState;

/**
 * State machine PoolLedger — **fungsi murni**, tanpa I/O, tanpa waktu, tanpa
 * keacakan. Diberi state dan transaksi, ia mengembalikan state baru; diberi
 * masukan yang sama, selamanya mengembalikan hasil yang sama.
 *
 * Kemurnian itu bukan estetika, ia yang membuat kriteria kelulusan fase ini
 * mungkin dibuktikan: *rebuild dari nol menghasilkan root yang identik dengan
 * state inkremental*. Begitu ada satu saja pembacaan jam, konfigurasi, atau
 * baris DB di jalur ini, dua node bisa menghasilkan root berbeda dari chain
 * yang identik — dan tak ada satu pun error yang menandainya.
 *
 * Yang **belum** dikerjakan di sini, dan sengaja tidak disamarkan sebagai
 * "lulus": validasi node #1–#13 (signature, cert, status member, reserve
 * effect, policy, leader lease). Fold hanya menegakkan konsistensi state —
 * seperti `App\Licensing\License\LicenseFold` yang juga sengaja tidak
 * memverifikasi signature/cert, dan menyerahkannya ke `ChainVerifier`.
 */
final class LedgerFold
{
    /**
     * @param  iterable<PoolBlock>  $blocks  urut menaik `sequence` dalam satu `ledger_epoch`
     *
     * @throws RejectedTransaction
     */
    public static function foldBlocks(iterable $blocks, ?LedgerState $from = null): LedgerState
    {
        $state = $from ?? LedgerState::empty();
        $expectedSequence = null;

        foreach ($blocks as $block) {
            // Body harus cocok komitmen header SEBELUM dipakai. Tanpa cek ini,
            // pemisahan header/body justru jadi lubang: header sah, isi ditukar.
            if (! $block->bodyMatchesRoot()) {
                throw RejectedTransaction::because(
                    RejectedTransaction::BODY_ROOT_MISMATCH,
                    "block sequence {$block->sequence}",
                );
            }

            if ($expectedSequence !== null && $block->sequence !== $expectedSequence) {
                throw RejectedTransaction::because(
                    RejectedTransaction::BLOCK_SEQUENCE_GAP,
                    "menunggu {$expectedSequence}, dapat {$block->sequence}",
                );
            }

            foreach ($block->transactions as $tx) {
                $state = self::apply($state, $tx);
            }

            $expectedSequence = $block->sequence + 1;
        }

        return $state;
    }

    /** @throws RejectedTransaction|UnsupportedAction */
    public static function apply(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        if (! $tx->action->isSupportedInLedgerFold()) {
            throw UnsupportedAction::for($tx->action);
        }

        $txId = $tx->txId();

        // Idempotensi: `intent_id` menutup retry jaringan (payload boleh beda
        // sedikit, mis. `accepted_at`), `tx_id` menutup duplikasi byte-identik.
        // Keduanya perlu — yang satu tidak menangkap kasus yang lain.
        if ($state->hasSeenIntent($tx->intentRef)) {
            throw RejectedTransaction::because(RejectedTransaction::INTENT_REPLAY, $tx->intentRef);
        }

        if ($state->hasSeenTx($txId)) {
            throw RejectedTransaction::because(RejectedTransaction::TX_REPLAY, $txId);
        }

        if (! $tx->shapeValidForAction()) {
            throw RejectedTransaction::because(
                RejectedTransaction::UNBALANCED,
                "action {$tx->action->value}",
            );
        }

        self::assertSubjectIsInvolved($tx);

        $state = match ($tx->action) {
            Action::AccountOpen => self::applyAccountOpen($state, $tx),
            Action::Mint => self::applyMint($state, $tx),
            Action::Transfer => self::applyTransfer($state, $tx),
            Action::ExchangeLock, Action::RedemptionLock => self::applyLock($state, $tx),
            Action::ExchangeUnlock, Action::RedemptionUnlock => self::applyUnlock($state, $tx),
            Action::RedemptionCommit => self::applyRedemptionCommit($state, $tx),
            Action::KeyRotate => self::applyKeyRotate($state, $tx),
            Action::AccountFreeze => self::applyStatusChange($state, $tx, AccountStatus::Frozen),
            Action::AccountUnfreeze => self::applyStatusChange($state, $tx, AccountStatus::Active),
            default => throw UnsupportedAction::for($tx->action),
        };

        return $state->recordApplied($tx->intentRef, $txId);
    }

    /**
     * Account subjek wajib benar-benar terlibat di transaksinya — pihak yang
     * `account_seq`-nya maju harus pihak yang saldonya bergerak.
     *
     * Tanpa ini, `subject_account_id` bisa menunjuk account pihak ketiga: seq
     * account orang lain ikut maju (membuat intent sah miliknya jadi gap dan
     * ditolak) padahal ia tak menyentuh transaksi itu sama sekali — penyensoran
     * yang tak meninggalkan jejak sebagai penyensoran.
     */
    private static function assertSubjectIsInvolved(LedgerTransaction $tx): void
    {
        $involved = match ($tx->action) {
            Action::AccountOpen, Action::KeyRotate,
            Action::AccountFreeze, Action::AccountUnfreeze => true,
            Action::Mint => self::mentions(array_map(fn (Credit $c) => $c->accountId, $tx->credits), $tx->subjectAccountId),
            default => self::mentions(array_map(fn (Debit $d) => $d->accountId, $tx->debits), $tx->subjectAccountId),
        };

        if (! $involved) {
            throw RejectedTransaction::because(
                RejectedTransaction::SUBJECT_MISMATCH,
                "{$tx->subjectAccountId} tidak muncul di baris nilai transaksi",
            );
        }
    }

    /** @param  list<string>  $accountIds */
    private static function mentions(array $accountIds, string $accountId): bool
    {
        foreach ($accountIds as $candidate) {
            if ($candidate === $accountId) {
                return true;
            }
        }

        return false;
    }

    private static function applyAccountOpen(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        if ($state->account($tx->subjectAccountId) !== null) {
            throw RejectedTransaction::because(RejectedTransaction::ACCOUNT_EXISTS, $tx->subjectAccountId);
        }

        if ($tx->accountSeq !== 0) {
            throw RejectedTransaction::because(
                RejectedTransaction::ACCOUNT_SEQ_GAP,
                "account_open wajib account_seq 0, dapat {$tx->accountSeq}",
            );
        }

        // `member_id`/`binding_ref` datang dari cermin intent di transaksi;
        // keabsahannya (member dikenal, binding active pada sequence itu)
        // adalah aturan #6/#7 di F1b.
        return $state->withAccount(AccountState::opened(
            $tx->subjectAccountId,
            $tx->subjectMemberId,
            $tx->subjectBindingRef,
        ));
    }

    private static function applyMint(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        $state = self::advanceSeq($state, $tx);

        foreach ($tx->credits as $credit) {
            $account = self::requireAccount($state, $credit->accountId);
            $state = $state->withAccount($account->credited($credit->amount));
        }

        // Mint menaikkan supply; batas atasnya (`allocation remainder`) adalah
        // aturan #10 — butuh `ReserveAllocation` yang belum ada, jadi ditegakkan
        // di F1b, bukan diam-diam dianggap terpenuhi di sini.
        return $state->withSupplyDelta($tx->totalCredits(), FineMg::zero());
    }

    private static function applyTransfer(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        $state = self::advanceSeq($state, $tx);

        foreach ($tx->debits as $debit) {
            $account = self::requireAccount($state, $debit->accountId);

            if (! $account->status->canBeDebited()) {
                throw RejectedTransaction::because(
                    RejectedTransaction::ACCOUNT_NOT_DEBITABLE,
                    "{$debit->accountId} berstatus {$account->status->value}",
                );
            }

            if (! $account->available()->atLeast($debit->amount)) {
                throw RejectedTransaction::because(
                    RejectedTransaction::INSUFFICIENT_AVAILABLE,
                    "{$debit->accountId} punya {$account->available()}, diminta {$debit->amount}",
                );
            }

            $state = $state->withAccount($account->debited($debit->amount));
        }

        foreach ($tx->credits as $credit) {
            $account = self::requireAccount($state, $credit->accountId);
            $state = $state->withAccount($account->credited($credit->amount));
        }

        // Supply tidak berubah: transfer memindahkan kepemilikan, tidak
        // mencetak maupun menghapus logam.
        return $state;
    }

    private static function applyLock(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        $state = self::advanceSeq($state, $tx);
        $locked = FineMg::zero();

        foreach ($tx->debits as $debit) {
            $account = self::requireAccount($state, $debit->accountId);

            if (! $account->status->canBeDebited()) {
                throw RejectedTransaction::because(
                    RejectedTransaction::ACCOUNT_NOT_DEBITABLE,
                    "{$debit->accountId} berstatus {$account->status->value}",
                );
            }

            if (! $account->available()->atLeast($debit->amount)) {
                throw RejectedTransaction::because(
                    RejectedTransaction::INSUFFICIENT_AVAILABLE,
                    "{$debit->accountId} punya {$account->available()}, dikunci {$debit->amount}",
                );
            }

            $state = $state->withAccount($account->locked($debit->amount));
            $locked = $locked->plus($debit->amount);
        }

        // Liability holder TIDAK berubah — lock cuma memindahkan
        // available→locked. Kalau lock menaikkan liability, satu exchange yang
        // menggantung akan terlihat seperti kewajiban pool yang bertambah.
        return $state->withLocksDelta($locked, FineMg::zero());
    }

    private static function applyUnlock(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        $state = self::advanceSeq($state, $tx);
        $released = FineMg::zero();

        foreach ($tx->debits as $debit) {
            $account = self::requireAccount($state, $debit->accountId);

            if (! $account->activeLocks->atLeast($debit->amount)) {
                throw RejectedTransaction::because(
                    RejectedTransaction::INSUFFICIENT_LOCKED,
                    "{$debit->accountId} terkunci {$account->activeLocks}, dilepas {$debit->amount}",
                );
            }

            $state = $state->withAccount($account->unlocked($debit->amount));
            $released = $released->plus($debit->amount);
        }

        return $state->withLocksDelta(FineMg::zero(), $released);
    }

    private static function applyRedemptionCommit(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        $state = self::advanceSeq($state, $tx);
        $settled = FineMg::zero();

        foreach ($tx->debits as $debit) {
            $account = self::requireAccount($state, $debit->accountId);

            // Commit hanya boleh melepas yang memang sudah dikunci
            // `redemption_lock`. Kalau boleh mendebit langsung dari available,
            // seluruh guna lock hilang: eksposurnya tak pernah terbooking dan
            // cap #14/#17 dievaluasi setelah logam fisik keluar.
            if (! $account->activeLocks->atLeast($debit->amount)) {
                throw RejectedTransaction::because(
                    RejectedTransaction::INSUFFICIENT_LOCKED,
                    "{$debit->accountId} terkunci {$account->activeLocks}, di-commit {$debit->amount}",
                );
            }

            $state = $state->withAccount($account->lockSettled($debit->amount));
            $settled = $settled->plus($debit->amount);
        }

        return $state
            ->withLocksDelta(FineMg::zero(), $settled)
            ->withSupplyDelta(FineMg::zero(), $settled);
    }

    private static function applyKeyRotate(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        // Rotasi mengganti spend key, bukan account: `account_id` tetap
        // `sha256(domain || master pubkey)` selamanya. Yang berubah di state
        // cuma `account_seq` — dan itu yang membuat rotasi tak bisa di-replay.
        return self::advanceSeq($state, $tx);
    }

    private static function applyStatusChange(LedgerState $state, LedgerTransaction $tx, AccountStatus $status): LedgerState
    {
        $account = self::requireAccount($state, $tx->subjectAccountId);
        $state = self::advanceSeq($state, $tx);

        return $state->withAccount($state->account($account->accountId)->withStatus($status));
    }

    /**
     * `account_seq` kontinu per account (aturan #8) — naik tepat satu, tak
     * pernah melompat dan tak pernah mundur. Ini penutup replay yang tidak
     * bergantung pada `intent_id`: intent baru dengan isi yang sama pun tetap
     * gagal kalau seq-nya sudah terpakai.
     */
    private static function advanceSeq(LedgerState $state, LedgerTransaction $tx): LedgerState
    {
        $account = self::requireAccount($state, $tx->subjectAccountId);

        if ($tx->accountSeq !== $account->accountSeq + 1) {
            throw RejectedTransaction::because(
                RejectedTransaction::ACCOUNT_SEQ_GAP,
                "{$tx->subjectAccountId} menunggu ".($account->accountSeq + 1).", dapat {$tx->accountSeq}",
            );
        }

        return $state->withAccount($account->withSeq($tx->accountSeq));
    }

    private static function requireAccount(LedgerState $state, string $accountId): AccountState
    {
        $account = $state->account($accountId);

        if ($account === null) {
            throw RejectedTransaction::because(RejectedTransaction::UNKNOWN_ACCOUNT, $accountId);
        }

        return $account;
    }
}
