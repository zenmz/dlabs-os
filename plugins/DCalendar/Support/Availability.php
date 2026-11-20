<?php

namespace App\Plugins\DCalendar\Support;

use App\AgentMesh\Presence\PresenceService;
use App\AgentMesh\ProjectRef;
use Carbon\CarbonImmutable;

/** Model-free free/busy: own events only (never schedule items), untitled blocks, titles only for events shared to the asking project. */
class Availability
{
    public const MAX_DAYS = 31;

    public const DEFAULT_DAYS = 7;

    // under core's 64 KB `data` limit with room for the envelope
    public const MAX_BYTES = 60_000;

    public function __construct(
        private OccurrenceExpander $expander,
        private Preferences $preferences,
    ) {}

    /** @return array{range: array{from: string, to: string}, presence: string, blocks: list<array>, shared: list<array>, truncated?: bool} */
    public function answer(?string $from, ?string $to, ?ProjectRef $project, CarbonImmutable $now): array
    {
        [$start, $end] = $this->clip($from, $to, $now);
        $presence = $this->presence();

        $intervals = [];
        $shared = [];
        if ($end->gt($start)) {
            foreach ($this->expander->between($start, $end) as $occ) {
                [$s, $e] = $this->bounds($occ);
                if (in_array($occ['show_as'], ['busy', 'focus'], true)) {
                    $intervals[] = [$s, $e, $occ['show_as']];
                }
                if ($project !== null && $this->sharedTo($occ, $project)) {
                    $shared[] = ['start' => $this->iso(max($s, $start->getTimestamp())), 'end' => $this->iso(min($e, $end->getTimestamp())), 'title' => $occ['title']];
                }
            }
            $manual = $this->manualFocus($now);
            if ($manual !== null) {
                $intervals[] = [$now->getTimestamp(), $manual, 'focus'];
            }
            foreach ($this->outsideHours($start, $end) as [$s, $e]) {
                $intervals[] = [$s, $e, 'outside_hours'];
            }
        }

        $blocks = $this->merge($intervals, $start->getTimestamp(), $end->getTimestamp());
        $data = [
            'range' => ['from' => $this->iso($start->getTimestamp()), 'to' => $this->iso($end->getTimestamp())],
            'presence' => $presence,
            'blocks' => $blocks,
            'shared' => $shared,
        ];

        return $this->fit($data);
    }

    /** Drops the latest shared titles first, then the latest blocks, until the answer fits; the result says it was cut. */
    public function fit(array $data): array
    {
        while (strlen(json_encode($data)) > self::MAX_BYTES && ($data['shared'] !== [] || $data['blocks'] !== [])) {
            if ($data['shared'] !== []) {
                array_pop($data['shared']);
            } else {
                array_pop($data['blocks']);
            }
            $data['truncated'] = true;
        }

        return $data;
    }

    public function summary(array $data): string
    {
        $counts = array_count_values(array_column($data['blocks'], 'kind'));

        return sprintf(
            'Free/busy %s to %s (UTC): presence %s; %d busy, %d focus, %d outside working hours; %d shared event(s).',
            $data['range']['from'], $data['range']['to'], $data['presence'],
            $counts['busy'] ?? 0, $counts['focus'] ?? 0, $counts['outside_hours'] ?? 0, count($data['shared']),
        );
    }

    /** @return array{0: CarbonImmutable, 1: CarbonImmutable} the past is never answered and the span is at most 31 days */
    public function clip(?string $from, ?string $to, CarbonImmutable $now): array
    {
        $now = $now->utc();
        $limit = $now->addDays(self::MAX_DAYS);
        $start = $this->parse($from) ?? $now;
        $end = $this->parse($to) ?? $now->addDays(self::DEFAULT_DAYS);
        $start = $start->lt($now) ? $now : ($start->gt($limit) ? $limit : $start);
        $end = $end->gt($limit) ? $limit : $end;

        return [$start, $end->lt($start) ? $start : $end];
    }

    private function parse(?string $value): ?CarbonImmutable
    {
        if (! is_string($value) || $value === '') {
            return null;
        }
        try {
            return CarbonImmutable::parse($value)->utc();
        } catch (\Throwable) {
            return null;
        }
    }

    private function presence(): string
    {
        return class_exists(PresenceService::class) ? app(PresenceService::class)->current() : 'online';
    }

    // A manual focus without an expiry lasts until the end of today's working hours (or one hour outside them).
    private function manualFocus(CarbonImmutable $now): ?int
    {
        if (! class_exists(PresenceService::class)) {
            return null;
        }
        $manual = app(PresenceService::class)->manual();
        if (($manual['status'] ?? null) !== 'focus') {
            return null;
        }
        if (is_string($manual['until'] ?? null)) {
            return CarbonImmutable::parse($manual['until'])->getTimestamp();
        }
        $zone = $this->preferences->zone();
        $local = $now->setTimezone($zone);
        $hours = $this->preferences->get()['working_hours'][(string) $local->dayOfWeek] ?? null;
        if ($hours) {
            $workEnd = CarbonImmutable::parse($local->toDateString().' '.$hours['end'], $zone);
            if ($workEnd->gt($now)) {
                return $workEnd->getTimestamp();
            }
        }

        return $now->addHour()->getTimestamp();
    }

    /** @return list<array{0:int, 1:int}> */
    private function outsideHours(CarbonImmutable $start, CarbonImmutable $end): array
    {
        $zone = $this->preferences->zone();
        $hours = $this->preferences->get()['working_hours'];
        $out = [];
        $day = $start->setTimezone($zone)->startOfDay();
        $last = $end->setTimezone($zone);
        while ($day->lt($last)) {
            $next = $day->addDay();
            $h = $hours[(string) $day->dayOfWeek] ?? null;
            if (! $h) {
                $out[] = [$day->getTimestamp(), $next->getTimestamp()];
            } else {
                $ws = CarbonImmutable::parse($day->toDateString().' '.$h['start'], $zone);
                $we = CarbonImmutable::parse($day->toDateString().' '.$h['end'], $zone);
                $out[] = [$day->getTimestamp(), $ws->getTimestamp()];
                $out[] = [$we->getTimestamp(), $next->getTimestamp()];
            }
            $day = $next;
        }

        return array_values(array_filter($out, fn ($i) => $i[1] > $i[0]));
    }

    /** Sweeps the boundaries: focus beats busy beats outside_hours; touching or overlapping blocks of one kind merge. */
    private function merge(array $intervals, int $from, int $to): array
    {
        $rank = ['outside_hours' => 1, 'busy' => 2, 'focus' => 3];
        $points = [$from => true, $to => true];
        foreach ($intervals as [$s, $e]) {
            foreach ([$s, $e] as $t) {
                if ($t > $from && $t < $to) {
                    $points[$t] = true;
                }
            }
        }
        ksort($points);
        $times = array_keys($points);

        $blocks = [];
        for ($i = 0; $i < count($times) - 1; $i++) {
            [$a, $b] = [$times[$i], $times[$i + 1]];
            $kind = null;
            foreach ($intervals as [$s, $e, $k]) {
                if ($s <= $a && $e >= $b && ($kind === null || $rank[$k] > $rank[$kind])) {
                    $kind = $k;
                }
            }
            if ($kind === null) {
                continue;
            }
            $prev = count($blocks) - 1;
            if ($prev >= 0 && $blocks[$prev]['kind'] === $kind && $blocks[$prev]['end_ts'] === $a) {
                $blocks[$prev]['end_ts'] = $b;
            } else {
                $blocks[] = ['start_ts' => $a, 'end_ts' => $b, 'kind' => $kind];
            }
        }

        return array_map(fn ($b) => ['start' => $this->iso($b['start_ts']), 'end' => $this->iso($b['end_ts']), 'kind' => $b['kind']], $blocks);
    }

    private function sharedTo(array $occ, ProjectRef $project): bool
    {
        $ref = $occ['project_ref'] ?? null;

        return $occ['visibility'] === 'shared' && is_array($ref)
            && $ref['provider'] === $project->provider && $ref['uid'] === $project->uid && $ref['creator'] === $project->creator;
    }

    /** @return array{0:int, 1:int} */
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

    private function iso(int $ts): string
    {
        return gmdate('Y-m-d\TH:i:s\Z', $ts);
    }
}
