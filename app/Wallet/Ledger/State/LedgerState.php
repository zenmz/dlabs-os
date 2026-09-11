<?php

namespace App\Wallet\Ledger\State;

use App\Wallet\Amount\FineMg;
use App\Wallet\Merkle\MerkleTree;

/**
 * Materialized state satu pool — immutable; setiap perubahan menghasilkan
 * instance baru.
 *
 * Immutable bukan preferensi gaya. Kriteria kelulusan fase ini adalah **rebuild
 * dari nol menghasilkan root yang identik dengan state inkremental**; dengan
 * objek yang bisa dimutasi, "state setelah transaksi ke-N" tidak punya
 * identitas yang bisa dipegang untuk dibandingkan, dan kebocoran mutasi dari
 * satu jalur ke jalur lain adalah persis kelas cacat yang membuat dua node
 * berbeda saldo tanpa error.
 */
final readonly class LedgerState
{
    /**
     * @param  array<string, AccountState>  $accounts  keyed by account_id
     * @param  array<string, true>  $seenIntentIds
     * @param  array<string, true>  $seenTxIds
     */
    private function __construct(
        public array $accounts,
        public FineMg $circulatingSupply,
        public FineMg $locksTotal,
        public array $seenIntentIds,
        public array $seenTxIds,
        public int $appliedTransactions,
    ) {}

    public static function empty(): self
    {
        return new self([], FineMg::zero(), FineMg::zero(), [], [], 0);
    }

    public function account(string $accountId): ?AccountState
    {
        return $this->accounts[$accountId] ?? null;
    }

    public function hasSeenIntent(string $intentId): bool
    {
        return isset($this->seenIntentIds[$intentId]);
    }

    public function hasSeenTx(string $txId): bool
    {
        return isset($this->seenTxIds[$txId]);
    }

    /**
     * `total_liability` seluruh pool — yang harus ditutup
     * `eligible_reserve >= allocated` (invariant #2). Sama dengan
     * `circulating_supply` bila tidak ada cacat; dihitung ulang dari akun
     * justru supaya perbedaannya kelihatan kalau ada.
     */
    public function totalLiability(): FineMg
    {
        return FineMg::sum(array_map(fn (AccountState $a) => $a->liability(), array_values($this->accounts)));
    }

    /**
     * Root state — **daun diurutkan `account_id`**, bukan urutan kemunculan.
     * Di situlah determinisme rebuild lahir: node yang menerima transaksi dalam
     * urutan berbeda tetap menghasilkan root yang sama selama himpunan
     * akhirnya sama.
     */
    public function accountStateRoot(): string
    {
        $accounts = $this->accounts;
        ksort($accounts, SORT_STRING);

        return MerkleTree::ofPayloads(array_values(array_map(
            fn (AccountState $a) => $a->payload(),
            $accounts
        )))->root();
    }

    public function withAccount(AccountState $account): self
    {
        $accounts = $this->accounts;
        $accounts[$account->accountId] = $account;

        return new self(
            $accounts,
            $this->circulatingSupply,
            $this->locksTotal,
            $this->seenIntentIds,
            $this->seenTxIds,
            $this->appliedTransactions,
        );
    }

    public function withSupplyDelta(FineMg $minted, FineMg $burned): self
    {
        return new self(
            $this->accounts,
            $this->circulatingSupply->plus($minted)->minus($burned),
            $this->locksTotal,
            $this->seenIntentIds,
            $this->seenTxIds,
            $this->appliedTransactions,
        );
    }

    public function withLocksDelta(FineMg $added, FineMg $removed): self
    {
        return new self(
            $this->accounts,
            $this->circulatingSupply,
            $this->locksTotal->plus($added)->minus($removed),
            $this->seenIntentIds,
            $this->seenTxIds,
            $this->appliedTransactions,
        );
    }

    public function recordApplied(string $intentId, string $txId): self
    {
        $intents = $this->seenIntentIds;
        $intents[$intentId] = true;
        $txIds = $this->seenTxIds;
        $txIds[$txId] = true;

        return new self(
            $this->accounts,
            $this->circulatingSupply,
            $this->locksTotal,
            $intents,
            $txIds,
            $this->appliedTransactions + 1,
        );
    }
}
