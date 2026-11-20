<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/** Guards the real `config/licensing.php`: `dlabsos-core` must have a trial allowance, or arming `core_gate` locks the owner out at once. */
class CoreTrialConfigTest extends TestCase
{
    use RefreshDatabase;

    private const CORE = 'dlabsos-core';

    public function test_core_has_trial_allowance_in_real_config(): void
    {
        $days = $this->app->make(TrialService::class)->trialDaysFor(self::CORE);

        $this->assertGreaterThan(
            0,
            $days,
            'dlabsos-core without a trial allowance: arming core_gate would lock the owner out at once.'
        );
        $this->assertLessThanOrEqual(TrialService::MAX_TRIAL_DAYS, $days);
    }

    public function test_core_gate_releases_through_trial_when_no_entitlement(): void
    {
        // Fresh install: zero entitlements, zero trial rows, exactly the state when `core_gate` is armed.
        $decision = $this->app->make(LicenseService::class)->require(self::CORE);

        $this->assertTrue($decision->allowed, 'core rejected although the trial should release it');
        $this->assertSame('trial', $decision->status);
        $this->assertDatabaseCount('license_trials', 1);
    }
}
