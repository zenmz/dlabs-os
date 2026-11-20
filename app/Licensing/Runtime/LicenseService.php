<?php

namespace App\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\LicenseStore;

/** Derives a `LicenseDecision` from the entitlement cache plus the local trial; used by `RequireLicense` and `GET /api/licenses/decision/{product_id}`. */
final class LicenseService
{
    public function __construct(
        private readonly LicenseStore $store,
        private readonly TrialService $trials,
    ) {}

    /** Runtime state as-is: reads an existing trial but never starts one. */
    public function status(string $productId): LicenseDecision
    {
        return $this->decide($productId, startTrial: false);
    }

    /** Action gate; `$options['allow_trial']` (default true) lets a trial open the door and start one if offered. */
    public function require(string $productId, array $options = []): LicenseDecision
    {
        $allowTrial = $options['allow_trial'] ?? true;

        return $this->decide($productId, startTrial: (bool) $allowTrial, allowTrial: (bool) $allowTrial);
    }

    private function decide(string $productId, bool $startTrial, bool $allowTrial = true): LicenseDecision
    {
        $record = $this->store->entitlementFor($productId);

        // Any entitlement, in any state, closes the trial path: a revoked license must not earn a fresh trial.
        if ($record !== null) {
            $state = EntitlementState::from($record->state);

            return new LicenseDecision(
                productId: $productId,
                status: $state->value,
                allowed: $state === EntitlementState::Active,
                licenseId: $record->license_id,
                effectiveExpiry: $record->effective_expiry,
                reasonCode: $record->reason_code,
            );
        }

        $trial = $startTrial
            ? $this->trials->startIfEligible($productId)
            : $this->trials->evaluate($productId);

        if ($trial->state === TrialState::Active && $allowTrial) {
            return new LicenseDecision(
                productId: $productId,
                status: TrialState::Active->value,
                allowed: true,
                effectiveExpiry: $trial->expiresAt,
                trial: $trial->toArray(),
            );
        }

        // No entitlement and the trial does not open the door: report the trial state if the product offers one, else `absent`.
        return new LicenseDecision(
            productId: $productId,
            status: $trial->state === TrialState::None ? EntitlementState::Absent->value : $trial->state->value,
            allowed: false,
            trial: $trial->state === TrialState::None ? null : $trial->toArray(),
        );
    }
}
