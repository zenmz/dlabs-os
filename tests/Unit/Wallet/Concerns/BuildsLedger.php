<?php

namespace Tests\Unit\Wallet\Concerns;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;

/**
 * Perakit transaksi/block untuk test ledger. Semua nilai deterministik —
 * tidak ada `time()`, tidak ada acak yang tak berseed — karena yang diuji di
 * sini justru determinisme itu sendiri.
 */
trait BuildsLedger
{
    private int $intentCounter = 0;

    protected function tx(
        Action $action,
        string $subject,
        int $accountSeq,
        array $debits = [],
        array $credits = [],
        ?string $intentRef = null,
    ): LedgerTransaction {
        $this->intentCounter++;

        return new LedgerTransaction(
            intentRef: $intentRef ?? 'intent_'.str_pad((string) $this->intentCounter, 5, '0', STR_PAD_LEFT),
            action: $action,
            subjectAccountId: $subject,
            subjectMemberId: 'member_of_'.$subject,
            subjectBindingRef: 'binding_of_'.$subject,
            accountSeq: $accountSeq,
            debits: $debits,
            credits: $credits,
            policyBundleHash: str_repeat('b2', 32),
            acceptedAt: 1_767_400_000 + $this->intentCounter,
            issuerSequence: 1_000 + $this->intentCounter,
        );
    }

    protected function debit(string $account, int $fineMg): Debit
    {
        return new Debit('member_of_'.$account, $account, 'binding_of_'.$account, FineMg::of($fineMg));
    }

    protected function credit(string $account, int $fineMg, CreditRole $role = CreditRole::Recipient): Credit
    {
        return new Credit('member_of_'.$account, $account, 'binding_of_'.$account, FineMg::of($fineMg), $role);
    }

    protected function open(string $account, int $seq = 0): LedgerTransaction
    {
        return $this->tx(Action::AccountOpen, $account, $seq);
    }

    protected function mint(string $account, int $fineMg, int $accountSeq): LedgerTransaction
    {
        return $this->tx(Action::Mint, $account, $accountSeq, credits: [$this->credit($account, $fineMg)]);
    }

    protected function transfer(string $from, string $to, int $fineMg, int $accountSeq): LedgerTransaction
    {
        return $this->tx(
            Action::Transfer,
            $from,
            $accountSeq,
            debits: [$this->debit($from, $fineMg)],
            credits: [$this->credit($to, $fineMg)],
        );
    }

    /** @param  list<LedgerTransaction>  $transactions */
    protected function block(int $sequence, array $transactions, ?string $prev = null): PoolBlock
    {
        return PoolBlock::of(
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            ledgerEpoch: 1,
            sequence: $sequence,
            prevBlockHash: $sequence === 0 ? null : ($prev ?? str_repeat('c3', 32)),
            createdAt: 1_767_398_000 + $sequence,
            trustDirectoryCheckpointRef: 'tdcheckpoint_88',
            policyBundleHash: str_repeat('b2', 32),
            transactions: $transactions,
        );
    }
}
