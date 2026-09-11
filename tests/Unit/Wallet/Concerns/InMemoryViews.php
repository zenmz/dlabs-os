<?php

namespace Tests\Unit\Wallet\Concerns;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Ledger\Validation\IntentRegistry;
use App\Wallet\Ledger\Validation\PolicyView;
use App\Wallet\Ledger\Validation\ReserveView;
use App\Wallet\Ledger\Validation\SignedIntent;
use App\Wallet\Ledger\Validation\TrustDirectoryView;
use App\Wallet\Reserve\MintAuthorization;
use App\Wallet\Reserve\ReserveAllocation;

/**
 * Double in-memory untuk empat read model. Ia hidup di `tests/` dan bukan di
 * `app/` dengan sengaja: implementasi sungguhannya membaca SQLite dan lahir di
 * F3, sementara yang dibutuhkan sekarang cuma sumber jawaban yang bisa diatur
 * per-skenario.
 *
 * `$atSequence` diabaikan di sini karena skenario F1b tidak menggerakkan status
 * sepanjang sequence — begitu F2/F3 melakukannya, double ini yang harus tumbuh,
 * bukan interface-nya yang disederhanakan.
 */
final class InMemoryViews implements IntentRegistry, PolicyView, ReserveView, TrustDirectoryView
{
    /** @var array<string, MembershipCert> */
    public array $memberships = [];

    /** @var array<string, WalletBindingCert> */
    public array $bindings = [];

    /** @var array<string, SignedIntent> */
    public array $intents = [];

    /** @var array<string, ReserveAllocation> */
    public array $allocations = [];

    /** @var array<string, MintAuthorization> */
    public array $mintAuthorizations = [];

    /** @var array<string, string> policy hash => settlement mode */
    public array $policies = [];

    public function membershipFor(string $memberId, int $atSequence): ?MembershipCert
    {
        return $this->memberships[$memberId] ?? null;
    }

    public function bindingFor(string $bindingRef, int $atSequence): ?WalletBindingCert
    {
        return $this->bindings[$bindingRef] ?? null;
    }

    public function bindingForAccount(string $accountId, int $atSequence): ?WalletBindingCert
    {
        foreach ($this->bindings as $binding) {
            if ($binding->accountId === $accountId) {
                return $binding;
            }
        }

        return null;
    }

    public function resolve(string $intentId): ?SignedIntent
    {
        return $this->intents[$intentId] ?? null;
    }

    public function allocation(string $allocationId): ?ReserveAllocation
    {
        return $this->allocations[$allocationId] ?? null;
    }

    public function mintAuthorization(string $mintAuthorizationId): ?MintAuthorization
    {
        return $this->mintAuthorizations[$mintAuthorizationId] ?? null;
    }

    public function available(string $policyBundleHash): bool
    {
        return isset($this->policies[$policyBundleHash]);
    }

    public function settlementModeFor(string $policyBundleHash): ?string
    {
        return $this->policies[$policyBundleHash] ?? null;
    }
}
