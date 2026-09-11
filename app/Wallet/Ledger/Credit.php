<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;

/** Satu baris credit logam; `role` wajib ({@see CreditRole}). */
final readonly class Credit
{
    public function __construct(
        public string $memberId,
        public string $accountId,
        public string $bindingRef,
        public FineMg $amount,
        public CreditRole $role,
    ) {}

    /** @return array<string, mixed> */
    public function payload(): array
    {
        return [
            'member_id' => $this->memberId,
            'account_id' => $this->accountId,
            'binding_ref' => $this->bindingRef,
            'fine_mg' => $this->amount->toInt(),
            'role' => $this->role->value,
        ];
    }
}
