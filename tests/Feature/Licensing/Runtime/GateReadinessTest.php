<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\GateSnapshot;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Carbon;
use Tests\TestCase;

/** Observation mode of the core gate: it must not alter what it observes (no core trial started) and records one row per day. */
class GateReadinessTest extends TestCase
{
    use RefreshDatabase;

    private const CORE = 'dlabsos-core';

    protected function tearDown(): void
    {
        Carbon::setTestNow();
        parent::tearDown();
    }

    private function gate(): GateReadiness
    {
        return $this->app->make(GateReadiness::class);
    }

    public function test_simulation_excludes_recovery_surfaces(): void
    {
        $recovery = (array) config('licensing.recovery_surfaces');
        $this->assertNotEmpty($recovery, 'daftar permukaan pemulihan kosong = pengarmiran menutup jalan keluarnya sendiri');

        $simulation = $this->gate()->simulate();

        foreach ($recovery as $slug) {
            $this->assertNotContains($slug, $simulation['slugs'], "recovery surface {$slug} must not be closed");
        }
        $this->assertSame(count($simulation['plugins']) + count($simulation['widgets']), $simulation['count']);
    }

    /** Widget counts are separate because their impact differs. */
    public function test_simulation_separates_installed_plugins_and_widgets(): void
    {
        $simulation = $this->gate()->simulate();

        $this->assertNotEmpty($simulation['widgets'], 'no widgets detected; the list source is wrong');
        $this->assertContains('dmarket-catalog', (array) config('licensing.recovery_surfaces'));
        $this->assertNotContains('dmarket-catalog', $simulation['plugins']);
    }

    public function test_snapshot_is_idempotent_within_a_day(): void
    {
        Carbon::setTestNow('2026-08-15 09:00:00');

        $pertama = $this->gate()->snapshotToday();
        Carbon::setTestNow('2026-08-15 23:00:00');
        $kedua = $this->gate()->snapshotToday();

        $this->assertSame($pertama->id, $kedua->id);
        $this->assertSame(1, GateSnapshot::query()->count());
    }

    public function test_next_day_produces_a_new_row(): void
    {
        Carbon::setTestNow('2026-08-15 09:00:00');
        $this->gate()->snapshotToday();

        Carbon::setTestNow('2026-08-16 09:00:00');
        $this->gate()->snapshotToday();

        $this->assertSame(2, GateSnapshot::query()->count());
    }

    /** Observation must not start the core trial. */
    public function test_snapshot_does_not_start_core_trial(): void
    {
        $this->gate()->snapshotToday();

        $this->assertSame('none', $this->app->make(TrialService::class)->evaluate(self::CORE)->state->value);
        $this->assertDatabaseMissing('license_trials', ['product_id' => self::CORE]);
    }

    /** A live trial proves the mechanism works, whatever the product. */
    public function test_snapshot_records_a_running_trial(): void
    {
        $this->app->make(TrialService::class)->startIfEligible('dlabsos-dkit');

        $snapshot = $this->gate()->snapshotToday();

        $this->assertCount(1, $snapshot->trials);
        $this->assertSame('dlabsos-dkit', $snapshot->trials[0]['product_id']);
        $this->assertNotNull($snapshot->trials[0]['days_left']);
        $this->assertFalse($snapshot->clock_suspicious);
    }

    public function test_healthy_day_streak_is_consecutive_and_broken_by_a_bad_day(): void
    {
        Carbon::setTestNow('2026-08-13 09:00:00');
        $this->gate()->snapshotToday();
        Carbon::setTestNow('2026-08-14 09:00:00');
        $buruk = $this->gate()->snapshotToday();
        Carbon::setTestNow('2026-08-15 09:00:00');
        $this->gate()->snapshotToday();

        // An empty test install always reads `stale` (no mesh sync ever); streak logic is under test, so make all three healthy first.
        GateSnapshot::query()->update(['stale' => false]);

        $this->assertSame(3, $this->gate()->summary()['healthy_streak_days']);

        // One bad day in the middle breaks the streak; it must not drown in an average.
        $buruk->update(['forked' => true]);

        $summary = $this->gate()->summary();
        $this->assertSame(1, $summary['healthy_streak_days']);
        $this->assertSame(3, $summary['observed_days']);
    }

    // Decision guard: the locked desktop must still answer "is the machine healthy", which is why `metrics` is in the recovery list.
    public function test_diagnostic_widget_stays_alive_when_desktop_locked(): void
    {
        $this->assertContains('metrics', (array) config('licensing.recovery_surfaces'));
        $this->assertNotContains('metrics', $this->gate()->simulate()['widgets']);
    }

    public function test_summary_reports_gate_still_off(): void
    {
        $summary = $this->gate()->summary();

        $this->assertFalse($summary['armed'], 'core_gate must not arm because of observation mode');
        $this->assertSame(config('licensing.core_gate'), $summary['armed']);
    }
}
