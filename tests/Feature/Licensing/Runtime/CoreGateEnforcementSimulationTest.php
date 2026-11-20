<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use ReflectionMethod;
use Tests\TestCase;

class CoreGateEnforcementSimulationTest extends TestCase
{
    use RefreshDatabase;

    private const CORE = 'dlabsos-core';

    private function license(): LicenseService
    {
        return $this->app->make(LicenseService::class);
    }

    private function trials(): TrialService
    {
        return $this->app->make(TrialService::class);
    }

    private function macOf(TrialRecord $record): string
    {
        $method = new ReflectionMethod(TrialService::class, 'macFor');

        return $method->invoke($this->trials(), $record);
    }

    public function test_core_trial_starts_automatically_for_30_days_on_first_require(): void
    {
        // Before require: status is absent / none
        $initialStatus = $this->license()->status(self::CORE);
        $this->assertFalse($initialStatus->allowed);
        $this->assertSame(EntitlementState::Absent->value, $initialStatus->status);

        // Require triggers startIfEligible
        $decision = $this->license()->require(self::CORE);
        $this->assertTrue($decision->allowed);
        $this->assertSame(TrialState::Active->value, $decision->status);
        $this->assertNotNull($decision->trial);
        $this->assertSame(30, $decision->trial['days_left']);
    }

    public function test_trial_time_transition_until_expiry(): void
    {
        $this->license()->require(self::CORE);

        // Simulate day 15 (15 days left)
        $record = TrialRecord::find(self::CORE);
        $this->assertNotNull($record);
        $record->expires_at = time() + (15 * 86400);
        $record->mac = $this->macOf($record);
        $record->save();

        $day15 = $this->license()->status(self::CORE);
        $this->assertTrue($day15->allowed);
        $this->assertSame(TrialState::Active->value, $day15->status);
        $this->assertSame(15, $day15->trial['days_left']);

        // Simulate expiry (expires_at 10 seconds in the past)
        $record->expires_at = time() - 10;
        $record->mac = $this->macOf($record);
        $record->save();

        $expired = $this->license()->status(self::CORE);
        $this->assertFalse($expired->allowed);
        $this->assertSame(TrialState::Expired->value, $expired->status);
    }

    public function test_detects_and_rejects_clock_rewind_manipulation(): void
    {
        $this->license()->require(self::CORE);

        // Simulate a high-water mark that once recorded a time 1 hour in the future
        $record = TrialRecord::find(self::CORE);
        $record->last_seen_wall_clock = time() + 3600;
        $record->mac = $this->macOf($record);
        $record->save();

        $suspicious = $this->license()->status(self::CORE);
        $this->assertTrue($suspicious->trial['clock_suspicious'] ?? false);
    }

    public function test_recovery_surface_unaffected_by_core_lock(): void
    {
        config(['licensing.core_gate' => true]);

        $gate = $this->app->make(GateReadiness::class);
        $simulation = $gate->simulate();
        $recovery = (array) config('licensing.recovery_surfaces');

        // Ensure no recovery surface is in the list to be blocked
        foreach ($recovery as $slug) {
            $this->assertNotContains($slug, $simulation['slugs']);
        }

        // Basic recovery endpoints still serve requests
        $response = $this->getJson('/api/licenses/status');
        $response->assertOk();
        $response->assertJsonPath('core_gate', true);
    }

    public function test_instant_recovery_once_valid_license_is_active(): void
    {
        $this->license()->require(self::CORE);

        // Exhaust the trial
        $record = TrialRecord::find(self::CORE);
        $record->expires_at = time() - 10;
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertFalse($this->license()->status(self::CORE)->allowed);

        // Simulate a valid entitlement registered in LicenseStore
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-genesis-core-001',
            'product_id' => self::CORE,
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Active->value,
            'effective_expiry' => null,
            'reason_code' => 'genesis_key',
        ]);

        // The gate opens immediately without a trial
        $recovered = $this->license()->require(self::CORE);
        $this->assertTrue($recovered->allowed);
        $this->assertSame(EntitlementState::Active->value, $recovered->status);
        $this->assertSame('lic-genesis-core-001', $recovered->licenseId);
    }
}
