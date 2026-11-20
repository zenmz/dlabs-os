<?php

namespace App\Licensing\Runtime;

use App\Licensing\License\EntitlementState;

/** Runtime decision for one product_id, consumed by `RequireLicense` and frontend `ctx.license`. */
final class LicenseDecision
{
    public function __construct(
        public readonly string $productId,
        public readonly string $status,
        public readonly bool $allowed,
        public readonly ?string $licenseId = null,
        public readonly ?int $effectiveExpiry = null,
        public readonly ?string $reasonCode = null,
        /** Set only when the decision involves a trial. */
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
