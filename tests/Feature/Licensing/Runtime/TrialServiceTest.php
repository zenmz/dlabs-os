<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\DB;
use Tests\TestCase;

class TrialServiceTest extends TestCase
{
    use RefreshDatabase;

    private const PRODUCT = 'dlabsos-uji-trial';

    protected function setUp(): void
    {
        parent::setUp();
        config(['licensing.trial_days' => ['default' => 0, self::PRODUCT => 30]]);
    }

    private function trials(): TrialService
    {
        return $this->app->make(TrialService::class);
    }

    public function test_start_creates_a_live_30_day_trial(): void
    {
        $evaluation = $this->trials()->startIfEligible(self::PRODUCT);

        $this->assertSame(TrialState::Active, $evaluation->state);
        $this->assertSame(30, $evaluation->daysLeft());
        $this->assertDatabaseCount('license_trials', 1);
    }

    public function test_start_offers_nothing_for_product_without_allowance(): void
    {
        $evaluation = $this->trials()->startIfEligible('produk-tanpa-jatah');

        $this->assertSame(TrialState::None, $evaluation->state);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_second_start_does_not_extend_trial(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        // Trial already over: calling start again must NOT grant a new allowance, or closing/reopening a window would renew it forever.
        TrialRecord::query()->update(['expires_at' => time() - 10]);
        $record = TrialRecord::find(self::PRODUCT);
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertSame(TrialState::Expired, $service->startIfEligible(self::PRODUCT)->state);
    }

    public function test_finished_trial_becomes_expired(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        $record = TrialRecord::find(self::PRODUCT);
        $record->started_at = time() - (31 * 86400);
        $record->expires_at = time() - 86400;
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertSame(TrialState::Expired, $service->evaluate(self::PRODUCT)->state);
    }

    // Attack: wind the clock back so the trial never ends. Calculation uses the HIGHEST clock ever seen, so rewinding adds no time.
    public function test_rewinding_clock_does_not_extend_trial(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        // High-water mark already past trial end (trial really over), then the machine clock is rewound far back.
        $record = TrialRecord::find(self::PRODUCT);
        $record->last_seen_wall_clock = $record->expires_at + 3600;
        $record->mac = $this->macOf($record);
        $record->save();

        $evaluation = $service->evaluate(self::PRODUCT);

        $this->assertSame(TrialState::Expired, $evaluation->state);
        $this->assertFalse($evaluation->allowsAccess());
        $this->assertTrue($evaluation->clockSuspicious);
    }

    // A forward clock jump (bad NTP, resumed VM, user-set date) later corrected must not lock the trial forever.
    public function test_clock_jumped_forward_then_corrected_is_still_usable(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        $record = TrialRecord::find(self::PRODUCT);
        $record->last_seen_wall_clock = time() + (5 * 86400); // masih di dalam masa coba 30 hari
        $record->mac = $this->macOf($record);
        $record->save();

        $evaluation = $service->evaluate(self::PRODUCT);

        $this->assertSame(TrialState::Active, $evaluation->state);
        $this->assertTrue($evaluation->allowsAccess());
        $this->assertTrue($evaluation->clockSuspicious, 'The clock must still be reported as suspicious.');
    }

    public function test_clock_shift_within_tolerance_stays_active(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        $record = TrialRecord::find(self::PRODUCT);
        $record->last_seen_wall_clock = time() + 60;
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertSame(TrialState::Active, $service->evaluate(self::PRODUCT)->state);
    }

    public function test_row_tampered_without_new_mac_becomes_tampered(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        // Extending expires_at directly in the DB (or copying a row from another machine) must not pass; the MAC binds all deciding fields.
        TrialRecord::query()->update(['expires_at' => time() + (999 * 86400)]);

        $evaluation = $service->evaluate(self::PRODUCT);

        $this->assertSame(TrialState::Tampered, $evaluation->state);
        $this->assertFalse($evaluation->allowsAccess());
    }

    public function test_high_water_mark_cannot_be_rewound_without_breaking_mac(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        TrialRecord::query()->update(['last_seen_wall_clock' => 1]);

        $this->assertSame(TrialState::Tampered, $service->evaluate(self::PRODUCT)->state);
    }

    public function test_active_entitlement_does_not_start_trial(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-aktif',
            'product_id' => self::PRODUCT,
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Active->value,
            'effective_expiry' => null,
            'reason_code' => null,
        ]);

        $decision = $this->app->make(LicenseService::class)->require(self::PRODUCT);

        $this->assertTrue($decision->allowed);
        $this->assertSame('active', $decision->status);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_require_starts_trial_and_opens_the_door(): void
    {
        $decision = $this->app->make(LicenseService::class)->require(self::PRODUCT);

        $this->assertTrue($decision->allowed);
        $this->assertSame('trial', $decision->status);
        $this->assertSame(30, $decision->trial['days_left']);
    }

    public function test_status_never_starts_a_trial(): void
    {
        $decision = $this->app->make(LicenseService::class)->status(self::PRODUCT);

        $this->assertFalse($decision->allowed);
        $this->assertSame('absent', $decision->status);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_allow_trial_false_closes_door_even_with_live_trial(): void
    {
        $service = $this->app->make(LicenseService::class);
        $service->require(self::PRODUCT);

        $decision = $service->require(self::PRODUCT, ['allow_trial' => false]);

        $this->assertFalse($decision->allowed);
        $this->assertSame('trial', $decision->trial['state']);
    }

    // Double click on LicenseGate: both requests see "no trial yet" and insert the same primary key; the loser must not 500.
    public function test_concurrent_start_does_not_throw_when_row_beaten_by_rival(): void
    {
        $service = $this->trials();
        $disisipkan = false;

        // Insert the rival row right after the lookup SELECT and before our own INSERT, else the catch branch is never reached.
        DB::listen(function ($query) use (&$disisipkan) {
            if ($disisipkan || ! str_starts_with(strtolower($query->sql), 'select')) {
                return;
            }
            if (! str_contains($query->sql, 'license_trials')) {
                return;
            }
            $disisipkan = true;
            $this->trials()->startIfEligible(self::PRODUCT);
        });

        $evaluation = $service->startIfEligible(self::PRODUCT);

        $this->assertTrue($disisipkan, 'The rival was never inserted; the test exercises nothing.');
        $this->assertSame(TrialState::Active, $evaluation->state);
        $this->assertDatabaseCount('license_trials', 1);
    }

    public function test_allowance_is_capped_at_30_days(): void
    {
        config(['licensing.trial_days' => ['default' => 0, self::PRODUCT => 9999]]);

        $this->assertSame(TrialService::MAX_TRIAL_DAYS, $this->trials()->trialDaysFor(self::PRODUCT));
    }

    /** Re-MAC after a test modifies a row, mimicking a legitimate TrialService write. */
    private function macOf(TrialRecord $record): string
    {
        $method = new \ReflectionMethod(TrialService::class, 'macFor');

        return $method->invoke($this->trials(), $record);
    }
}
