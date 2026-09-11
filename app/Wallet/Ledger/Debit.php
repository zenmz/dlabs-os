<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;

/**
 * Satu baris debit logam (30-asset-chain-schema.md §Canonical transaction).
 *
 * Debit **tidak punya `role`** — itu bukan kelalaian: role menjelaskan kenapa
 * seseorang menerima logam (recipient/fee/residual), dan pertanyaan itu tidak
 * ada di sisi keluar. Debit dan credit dibuat dua kelas terpisah supaya tidak
 * mungkin ada credit tanpa role yang lolos hanya karena field-nya opsional.
 */
final readonly class Debit
{
    public function __construct(
        public string $memberId,
        public string $accountId,
        public string $bindingRef,
        public FineMg $amount,
    ) {}

    /** @return array<string, mixed> */
    public function payload(): array
    {
        return [
            'member_id' => $this->memberId,
            'account_id' => $this->accountId,
            'binding_ref' => $this->bindingRef,
            'fine_mg' => $this->amount->toInt(),
        ];
    }
}
