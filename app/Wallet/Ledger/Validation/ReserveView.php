<?php

namespace App\Wallet\Ledger\Validation;

use App\Wallet\Reserve\MintAuthorization;
use App\Wallet\Reserve\ReserveAllocation;

/**
 * Registry allocation — **global per custody network**, bukan per pool. Itulah
 * yang membuat satu reserve tidak dapat di-mint dua kali oleh issuer berbeda;
 * kalau tiap pool memegang registry-nya sendiri, dua pool yang menunjuk lot
 * yang sama masing-masing merasa berhak dan keduanya benar menurut datanya
 * sendiri.
 */
interface ReserveView
{
    public function allocation(string $allocationId): ?ReserveAllocation;

    public function mintAuthorization(string $mintAuthorizationId): ?MintAuthorization;
}
