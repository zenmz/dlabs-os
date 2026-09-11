<?php

namespace App\Wallet\Reserve;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Izin mencetak, menunjuk allocation remainder yang persis dipakai
 * (25-physical-verification.md §Mint authorization).
 *
 * "Mint bukan sekadar entry issuer" — tanpa objek ini, satu-satunya yang
 * membatasi pencetakan adalah kehati-hatian issuer sendiri, dan itu bukan
 * pembatas. Yang dikodekan di sini dua persamaan yang harus dipenuhi
 * bersamaan: jumlah SELURUH metal credit (termasuk fee DLabs gram-native)
 * sama dengan kenaikan `issued_liability_fine_mg`, dan jumlah itu muat di
 * remainder allocation yang ditunjuk.
 *
 * Fee fiat (mode opsional) sengaja tidak punya tempat di persamaan mana pun di
 * sini: ia tidak menciptakan maupun mengurangi supply.
 */
final readonly class MintAuthorization extends SignedStruct
{
    /**
     * @param  list<array{account_id: string, role: string, fine_mg: FineMg}>  $metalCredits
     * @param  list<array<string, mixed>>  $fiatFeeBillingRefs
     * @param  array{allocation_authority: string, issuer: string}  $signatures
     */
    public function __construct(
        public string $mintAuthorizationId,
        public string $allocationId,
        public string $issuerId,
        public string $assetSpecId,
        public FineMg $liabilityIncrease,
        public array $metalCredits,
        public string $policyBundleHash,
        public array $signatures,
        public array $fiatFeeBillingRefs = [],
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_MINT_AUTHORIZATION;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'mint_authorization_id' => $this->mintAuthorizationId,
            'allocation_id' => $this->allocationId,
            'issuer_id' => $this->issuerId,
            'asset_spec_id' => $this->assetSpecId,
            'liability_increase_fine_mg' => $this->liabilityIncrease->toInt(),
            'metal_credits' => array_map(
                fn (array $c) => [
                    'account_id' => $c['account_id'],
                    'role' => $c['role'],
                    'fine_mg' => $c['fine_mg']->toInt(),
                ],
                $this->metalCredits
            ),
            'policy_bundle_hash' => $this->policyBundleHash,
            'fiat_fee_billing_refs' => $this->fiatFeeBillingRefs,
            'signatures' => $this->signatures,
        ];
    }

    public function totalCredits(): FineMg
    {
        return FineMg::sum(array_map(fn (array $c) => $c['fine_mg'], $this->metalCredits));
    }

    /**
     * Seluruh metal credit = kenaikan liability. Fee gram-native ikut di
     * `metal_credits` seperti role lain — kalau ia dikecualikan, tiap mint
     * menerbitkan kewajiban yang lebih kecil dari logam yang beredar, dan
     * selisihnya menumpuk diam-diam sebagai supply tanpa backing.
     */
    public function creditsMatchLiability(): bool
    {
        return $this->totalCredits()->equals($this->liabilityIncrease);
    }

    /** Otorisasi ini memang untuk allocation yang sedang diperiksa, bukan allocation lain. */
    public function authorizes(ReserveAllocation $allocation): bool
    {
        return hash_equals($this->allocationId, $allocation->allocationId)
            && hash_equals($this->issuerId, $allocation->issuerId)
            && hash_equals($this->assetSpecId, $allocation->assetSpecId);
    }
}
