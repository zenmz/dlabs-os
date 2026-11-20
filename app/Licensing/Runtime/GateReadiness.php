<?php

namespace App\Licensing\Runtime;

use App\Contracts\InstalledSurfaces;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Support\Carbon;

/** Observation-only readiness of the core gate (`licensing.core_gate` stays off); never gates anything. */
final class GateReadiness
{
    public const string CORE_PRODUCT_ID = 'dlabsos-core';

    public function __construct(
        private readonly LicenseService $license,
        private readonly TrialService $trials,
        private readonly LicenseFreshness $freshness,
        // Core contract, not PluginManager: the license engine must not pull in plugin code.
        private readonly InstalledSurfaces $surfaces,
    ) {}

    /**
     * Surfaces that WOULD close if the gate were armed today: installed plugins and widgets minus `licensing.recovery_surfaces`.
     *
     * @return array{plugins: string[], widgets: string[], slugs: string[], count: int}
     */
    public function simulate(): array
    {
        $recovery = (array) config('licensing.recovery_surfaces', []);

        $plugins = array_values(array_diff($this->surfaces->pluginSlugs(), $recovery));
        $widgets = array_values(array_diff($this->surfaces->widgetSlugs(), $recovery));
        sort($plugins);
        sort($widgets);

        return [
            'plugins' => $plugins,
            'widgets' => $widgets,
            'slugs' => [...$plugins, ...$widgets],
            'count' => count($plugins) + count($widgets),
        ];
    }

    /** Idempotent: records the state as-is via `status()`, which never starts a trial. */
    public function snapshotToday(): GateSnapshot
    {
        // The day follows `app.timezone` (UTC), like every other timestamp in the app.
        $today = Carbon::now()->toDateString();

        // whereDate: the `date` cast stores a time component, so a raw string compare would miss.
        $existing = GateSnapshot::query()->whereDate('observed_on', $today)->first();
        if ($existing !== null) {
            return $existing;
        }

        $core = $this->license->status(self::CORE_PRODUCT_ID);
        $trials = $this->runningTrials();
        $freshness = $this->freshness->summary();
        $simulation = $this->simulate();

        return GateSnapshot::query()->create([
            'observed_on' => $today,
            'core_status' => $core->status,
            'core_allowed' => $core->allowed,
            'trials' => $trials,
            'clock_suspicious' => collect($trials)->contains(fn (array $t) => $t['clock_suspicious'] ?? false),
            'stale' => (bool) ($freshness['stale'] ?? false),
            'forked' => (bool) ($freshness['forked'] ?? false),
            'would_block_count' => $simulation['count'],
            'would_block_slugs' => $simulation['slugs'],
        ]);
    }

    /** Today's state plus the number of consecutive healthy days ending today. */
    public function summary(): array
    {
        $today = $this->snapshotToday();

        return [
            'armed' => (bool) config('licensing.core_gate', false),
            'core_status' => $today->core_status,
            'core_allowed' => $today->core_allowed,
            'trials' => $today->trials,
            'clock_suspicious' => $today->clock_suspicious,
            'stale' => $today->stale,
            'forked' => $today->forked,
            'healthy_streak_days' => $this->healthyStreakDays(),
            'observed_days' => GateSnapshot::query()->count(),
            'would_block' => $this->simulate(),
        ];
    }

    private function healthyStreakDays(): int
    {
        $streak = 0;

        foreach (GateSnapshot::query()->orderByDesc('observed_on')->get() as $snapshot) {
            if (! $snapshot->isHealthy()) {
                break;
            }
            $streak++;
        }

        return $streak;
    }

    /**
     * Trials actually running, for any product (the core trial does not exist while the gate is off).
     *
     * @return array<int, array<string, mixed>>
     */
    private function runningTrials(): array
    {
        return TrialRecord::query()->orderBy('product_id')->get()
            ->map(fn (TrialRecord $t) => [
                'product_id' => $t->product_id,
                ...$this->trials->evaluate($t->product_id)->toArray(),
            ])
            ->all();
    }
}
