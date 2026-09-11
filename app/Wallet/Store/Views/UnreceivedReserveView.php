<?php

namespace App\Wallet\Store\Views;

use App\Wallet\Ledger\Validation\ReserveView;
use App\Wallet\Reserve\MintAuthorization;
use App\Wallet\Reserve\ReserveAllocation;

/**
 * Registry allocation milik node yang belum punya pipeline reserve (F4).
 *
 * Sama alasannya dengan {@see UnreceivedIntentRegistry}: konsekuensinya adalah
 * block ber-`mint` ditolak aturan #10 di sini, dan itu jawaban yang benar untuk
 * node yang tak punya cara memeriksa allocation-nya.
 */
final class UnreceivedReserveView implements ReserveView
{
    public function allocation(string $allocationId): ?ReserveAllocation
    {
        return null;
    }

    public function mintAuthorization(string $mintAuthorizationId): ?MintAuthorization
    {
        return null;
    }
}
