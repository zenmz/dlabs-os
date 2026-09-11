<?php

namespace App\Wallet\Ledger\Validation;

/** Sumber `TransactionIntent` yang dirujuk sebuah transaksi (aturan #5/#8). */
interface IntentRegistry
{
    public function resolve(string $intentId): ?SignedIntent;
}
