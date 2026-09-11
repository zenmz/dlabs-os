<?php

namespace App\Wallet\Ledger\State;

use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\Conservation;

/**
 * State satu account, hasil fold event — bukan sumber kebenaran independen
 * (30-asset-chain-schema.md §Materialized state: "snapshot tidak menjadi sumber
 * kebenaran").
 *
 * Yang disimpan adalah **total kredit dan total debit kumulatif**, bukan saldo
 * jadi. Saldo diturunkan ({@see self::available()}), dan itu disengaja: dengan
 * menyimpan saldo langsung, satu penulisan yang meleset jadi permanen dan tak
 * bisa dibedakan dari saldo yang sah; dengan menyimpan totalnya, angka yang
 * salah selalu bisa dilacak balik ke transaksi yang menyebabkannya.
 */
final readonly class AccountState
{
    public function __construct(
        public string $accountId,
        public string $memberId,
        public string $bindingRef,
        public AccountStatus $status,
        public int $accountSeq,
        public FineMg $totalCredits,
        public FineMg $totalDebits,
        public FineMg $activeLocks,
    ) {}

    public static function opened(string $accountId, string $memberId, string $bindingRef): self
    {
        return new self(
            $accountId,
            $memberId,
            $bindingRef,
            AccountStatus::Active,
            0,
            FineMg::zero(),
            FineMg::zero(),
            FineMg::zero(),
        );
    }

    public function available(): FineMg
    {
        return Conservation::available($this->totalCredits, $this->totalDebits, $this->activeLocks);
    }

    /** `total_liability = available + active_locks` — lock TIDAK menambah liability. */
    public function liability(): FineMg
    {
        return Conservation::liabilityFromBalances($this->available(), $this->activeLocks);
    }

    public function credited(FineMg $amount): self
    {
        return $this->with(totalCredits: $this->totalCredits->plus($amount));
    }

    public function debited(FineMg $amount): self
    {
        return $this->with(totalDebits: $this->totalDebits->plus($amount));
    }

    public function locked(FineMg $amount): self
    {
        return $this->with(activeLocks: $this->activeLocks->plus($amount));
    }

    public function unlocked(FineMg $amount): self
    {
        return $this->with(activeLocks: $this->activeLocks->minus($amount));
    }

    /**
     * Melepas lock **sekaligus** mendebit — jalur `redemption_commit`, saat
     * logam benar-benar keluar dari sirkulasi. Dibuat satu operasi supaya tidak
     * pernah ada keadaan antara di mana lock sudah lepas tapi debit belum
     * tercatat (di situ saldo terlihat naik sesaat).
     */
    public function lockSettled(FineMg $amount): self
    {
        return $this->with(
            totalDebits: $this->totalDebits->plus($amount),
            activeLocks: $this->activeLocks->minus($amount),
        );
    }

    public function withStatus(AccountStatus $status): self
    {
        return $this->with(status: $status);
    }

    public function withSeq(int $accountSeq): self
    {
        return $this->with(accountSeq: $accountSeq);
    }

    public function withBinding(string $bindingRef): self
    {
        return $this->with(bindingRef: $bindingRef);
    }

    /**
     * Daun `account_state_root`. Urutan key ditentukan canonical encoding, jadi
     * susunan di sini tidak berpengaruh — yang berpengaruh adalah **apa saja**
     * yang ikut. `account_seq` wajib ikut: tanpa itu, dua state dengan saldo
     * sama tapi posisi replay berbeda menghasilkan root yang sama, dan replay
     * detection kehilangan pegangan di level root.
     *
     * @return array<string, mixed>
     */
    public function payload(): array
    {
        return [
            'account_id' => $this->accountId,
            'member_id' => $this->memberId,
            'binding_ref' => $this->bindingRef,
            'status' => $this->status->value,
            'account_seq' => $this->accountSeq,
            'total_credits_fine_mg' => $this->totalCredits->toInt(),
            'total_debits_fine_mg' => $this->totalDebits->toInt(),
            'active_locks_fine_mg' => $this->activeLocks->toInt(),
        ];
    }

    private function with(
        ?AccountStatus $status = null,
        ?int $accountSeq = null,
        ?FineMg $totalCredits = null,
        ?FineMg $totalDebits = null,
        ?FineMg $activeLocks = null,
        ?string $bindingRef = null,
    ): self {
        return new self(
            $this->accountId,
            $this->memberId,
            $bindingRef ?? $this->bindingRef,
            $status ?? $this->status,
            $accountSeq ?? $this->accountSeq,
            $totalCredits ?? $this->totalCredits,
            $totalDebits ?? $this->totalDebits,
            $activeLocks ?? $this->activeLocks,
        );
    }
}
