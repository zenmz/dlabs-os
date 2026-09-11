<?php

namespace App\Licensing\Runtime;

use App\Licensing\License\EntitlementState;

/**
 * Hasil keputusan runtime untuk satu product_id — dikonsumsi
 * `RequireLicense` middleware & `ctx.license` frontend.
 *
 * `allowed` true kalau entitlement `active` ATAU masa coba masih hidup.
 * Status `trial`/`trial-expired`/`trial-tampered` datang dari `Trial\TrialState`.
 * Jam mesin yang mundur BUKAN status tersendiri — ia penanda
 * `trial.clock_suspicious`, karena perhitungan masa coba memakai jam
 * tertinggi yang pernah dilihat sehingga memundurkan jam sudah sia-sia
 * dengan sendirinya. `stale`/`forked` (freshness) hidup di LicenseFreshness.
 */
final class LicenseDecision
{
    public function __construct(
        public readonly string $productId,
        public readonly string $status,
        public readonly bool $allowed,
        public readonly ?string $licenseId = null,
        public readonly ?int $effectiveExpiry = null,
        public readonly ?string $reasonCode = null,
        /** Terisi hanya kalau keputusan ini menyangkut masa coba. */
        public readonly ?array $trial = null,
    ) {}

    public static function absent(string $productId): self
    {
        return new self($productId, EntitlementState::Absent->value, allowed: false);
    }

    public function toArray(): array
    {
        return [
            'product_id' => $this->productId,
            'status' => $this->status,
            'allowed' => $this->allowed,
            'license_id' => $this->licenseId,
            'effective_expiry' => $this->effectiveExpiry,
            'reason_code' => $this->reasonCode,
            'trial' => $this->trial,
        ];
    }
}
