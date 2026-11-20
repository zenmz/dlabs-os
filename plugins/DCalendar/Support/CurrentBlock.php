<?php

namespace App\Plugins\DCalendar\Support;

use App\AgentMesh\Contracts\AvailabilitySource;
use Carbon\CarbonImmutable;

/** The busy/focus block running now, for core presence; titles never leave this class. */
class CurrentBlock implements AvailabilitySource
{
    // Long enough to cover any single occurrence that is still running and anything chained right after it.
    private const LOOK_BACK_DAYS = 2;

    private const LOOK_AHEAD_DAYS = 2;

    public function __construct(private OccurrenceExpander $expander) {}

    public function currentBlock(): ?array
    {
        return $this->at(CarbonImmutable::now());
    }

    /** @return array{state: 'busy'|'focus', until: ?string}|null focus wins where both run; until = when that state stops */
    public function at(CarbonImmutable $now): ?array
    {
        $intervals = [];
        foreach ($this->expander->between($now->subDays(self::LOOK_BACK_DAYS), $now->addDays(self::LOOK_AHEAD_DAYS)) as $occ) {
            if (! in_array($occ['show_as'], ['busy', 'focus'], true)) {
                continue;
            }
            [$start, $end] = $this->bounds($occ);
            $intervals[] = ['start' => $start, 'end' => $end, 'state' => $occ['show_as']];
        }

        $state = $this->stateAt($intervals, $now->getTimestamp());
        if ($state === null) {
            return null;
        }

        $boundaries = [];
        foreach ($intervals as $i) {
            foreach ([$i['start'], $i['end']] as $t) {
                if ($t > $now->getTimestamp()) {
                    $boundaries[$t] = true;
                }
            }
        }
        ksort($boundaries);
        foreach (array_keys($boundaries) as $t) {
            if ($this->stateAt($intervals, $t) !== $state) {
                return ['state' => $state, 'until' => CarbonImmutable::createFromTimestamp($t)->utc()->toIso8601String()];
            }
        }

        return ['state' => $state, 'until' => null];
    }

    private function stateAt(array $intervals, int $t): ?string
    {
        $state = null;
        foreach ($intervals as $i) {
            if ($i['start'] <= $t && $t < $i['end']) {
                if ($i['state'] === 'focus') {
                    return 'focus';
                }
                $state = 'busy';
            }
        }

        return $state;
    }

    // All-day events span midnight to midnight in the zone they were created in.
    private function bounds(array $occ): array
    {
        if ($occ['all_day']) {
            return [
                CarbonImmutable::createFromFormat('!Y-m-d', $occ['start_date'], $occ['tzid'])->getTimestamp(),
                CarbonImmutable::createFromFormat('!Y-m-d', $occ['end_date'], $occ['tzid'])->getTimestamp(),
            ];
        }

        return [CarbonImmutable::parse($occ['start'])->getTimestamp(), CarbonImmutable::parse($occ['end'])->getTimestamp()];
    }
}
