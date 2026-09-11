<?php

namespace App\Wallet\Reserve;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Bagian sebuah lot yang dialokasikan ke satu issuer sebagai backing
 * (25-physical-verification.md §ReserveAllocation).
 *
 * Registry-nya **global per custody network** — itulah yang membuat satu
 * reserve tidak bisa di-mint dua kali oleh issuer berbeda. Karena itu `mint`
 * merujuk `allocation_id`, bukan sekadar `lot_id`: dengan `lot_id` saja, dua
 * issuer yang sama-sama menunjuk lot yang sama masing-masing merasa berhak.
 */
final readonly class ReserveAllocation extends SignedStruct
{
    public const string STATUS_ACTIVE = 'active';

    public const string STATUS_SUSPENDED = 'suspended';

    public const string STATUS_CLOSED = 'closed';

    /** @param  array{allocation_authority: string, custodian: string}  $signatures */
    public function __construct(
        public string $allocationId,
        public string $lotId,
        public string $issuerId,
        public string $assetSpecId,
        public FineMg $allocated,
        public FineMg $issuedLiability,
        public FineMg $activeLock,
        public string $status,
        public int $sequence,
        public array $signatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_RESERVE_ALLOCATION;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'allocation_id' => $this->allocationId,
            'lot_id' => $this->lotId,
            'issuer_id' => $this->issuerId,
            'asset_spec_id' => $this->assetSpecId,
            'allocated_fine_mg' => $this->allocated->toInt(),
            'issued_liability_fine_mg' => $this->issuedLiability->toInt(),
            'active_lock_fine_mg' => $this->activeLock->toInt(),
            'status' => $this->status,
            'sequence' => $this->sequence,
            'signatures' => $this->signatures,
        ];
    }

    /**
     * Ruang mint yang tersisa: `allocated − issued_liability − active_lock`.
     *
     * `issued_liability_fine_mg` adalah **backing requirement saat ini**, bukan
     * counter kumulatif (dinyatakan eksplisit di dokumen, dan mudah keliru).
     * Kalau diperlakukan kumulatif, remainder cuma mengecil seumur hidup
     * allocation: `redemption_commit` yang menurunkan liability tidak pernah
     * mengembalikan ruang mint, dan pool berhenti bisa mencetak walau logamnya
     * masih utuh di vault.
     */
    public function remaining(): FineMg
    {
        return $this->allocated->minus($this->issuedLiability)->minus($this->activeLock);
    }

    public function isActive(): bool
    {
        return $this->status === self::STATUS_ACTIVE;
    }

    /**
     * Invariant #2 di level satu allocation: backing tak pernah boleh lebih
     * kecil dari kewajiban yang sudah diterbitkan di atasnya.
     */
    public function backingHolds(): bool
    {
        return $this->allocated->atLeast($this->issuedLiability->plus($this->activeLock));
    }

    public function canMint(FineMg $amount): bool
    {
        return $this->isActive() && $this->remaining()->atLeast($amount);
    }
}
