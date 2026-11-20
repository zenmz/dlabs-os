<?php

namespace App\Plugins\DCalendar\Support;

use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Models\ReminderDelivery;
use Carbon\CarbonImmutable;
use Illuminate\Database\UniqueConstraintViolationException;

/** Computed from current event data on every read (a moved event never fires at its old time); a unique delivery row makes a claim exactly-once. */
class ReminderScheduler
{
    public const MAX_OFFSET_MINUTES = 40320;

    public const MIN_ALL_DAY_OFFSET = -1440;

    public const MISSED_LOOKBACK_HOURS = 24;

    // A claim slightly early still counts: the browser timer and the server clock are not in lockstep.
    public const CLAIM_EARLY_SECONDS = 60;

    public function __construct(private OccurrenceExpander $expander) {}

    /** @return list<array<string,mixed>> reminders due in [from, to), sorted by due time */
    public function between(CarbonImmutable $from, CarbonImmutable $to): array
    {
        $windowEnd = $to->addMinutes(self::MAX_OFFSET_MINUTES);
        $windowStart = $from->subDays(2);
        // the later of create and edit: a reminder already past when the event was last saved was never pending
        $saved = Event::query()->get(['id', 'created_at', 'updated_at'])
            ->mapWithKeys(fn ($e) => [$e->id => max($e->created_at, $e->updated_at ?? $e->created_at)]);

        $out = [];
        foreach ($this->expander->between($windowStart, $windowEnd) as $occ) {
            if ($occ['reminders'] === []) {
                continue;
            }
            $start = $this->startOf($occ);
            foreach ($occ['reminders'] as $offset) {
                $due = $start->subMinutes($offset);
                if ($due->lt($from) || $due->gte($to)) {
                    continue;
                }
                if (isset($saved[$occ['event_id']]) && $due->lt(CarbonImmutable::parse($saved[$occ['event_id']])->subSeconds(self::CLAIM_EARLY_SECONDS))) {
                    continue;
                }
                $out[] = [
                    'event_id' => $occ['event_id'],
                    'occurrence_start' => $this->key($occ),
                    'offset_minutes' => $offset,
                    'due_at' => $due->utc()->format('Y-m-d\TH:i:s\Z'),
                    'title' => $occ['title'],
                    'location' => $occ['location'],
                    'all_day' => $occ['all_day'],
                    'start' => $occ['start'] ?? null,
                    'start_date' => $occ['start_date'] ?? null,
                    'tzid' => $occ['tzid'],
                    'show_as' => $occ['show_as'],
                ];
            }
        }
        usort($out, fn ($a, $b) => strcmp($a['due_at'], $b['due_at']));

        return $this->withoutHandled($out);
    }

    /** @return list<array<string,mixed>> */
    public function upcoming(CarbonImmutable $now, int $horizonMinutes): array
    {
        return $this->between($now->subMinutes(2), $now->addMinutes($horizonMinutes));
    }

    /** @return list<array<string,mixed>> due before now minus a grace period, never claimed or dismissed */
    public function missed(CarbonImmutable $now): array
    {
        return $this->between($now->subHours(self::MISSED_LOOKBACK_HOURS), $now->subMinutes(2));
    }

    /** @return array{claimed: bool, reason: ?string} reason: early (not due yet), taken (another tab won), unknown */
    public function claim(int $eventId, string $occurrenceStart, int $offset, CarbonImmutable $now): array
    {
        $key = ['event_id' => $eventId, 'occurrence_start' => $occurrenceStart, 'offset_minutes' => $offset];
        if (ReminderDelivery::where($key)->exists()) {
            return ['claimed' => false, 'reason' => 'taken'];
        }
        $matches = fn (array $r) => $r['event_id'] === $eventId && $r['occurrence_start'] === $occurrenceStart && $r['offset_minutes'] === $offset;
        $match = collect($this->between($now->subHours(self::MISSED_LOOKBACK_HOURS), $now->addSeconds(self::CLAIM_EARLY_SECONDS)))->first($matches);
        if ($match === null) {
            $later = collect($this->between($now->addSeconds(self::CLAIM_EARLY_SECONDS), $now->addDay()))->first($matches);

            return ['claimed' => false, 'reason' => $later ? 'early' : 'unknown'];
        }
        try {
            ReminderDelivery::create($key + ['due_at' => CarbonImmutable::parse($match['due_at']), 'delivered_at' => $now]);
        } catch (UniqueConstraintViolationException) {
            return ['claimed' => false, 'reason' => 'taken'];
        }

        return ['claimed' => true, 'reason' => null];
    }

    /** @param list<array{event_id:int, occurrence_start:string, offset_minutes:int}> $items */
    public function dismiss(array $items, CarbonImmutable $now): int
    {
        $missed = collect($this->missed($now));
        $count = 0;
        foreach ($items as $item) {
            $match = $missed->first(fn ($r) => $r['event_id'] === (int) $item['event_id'] && $r['occurrence_start'] === $item['occurrence_start'] && $r['offset_minutes'] === (int) $item['offset_minutes']);
            if ($match === null) {
                continue;
            }
            ReminderDelivery::firstOrCreate(
                ['event_id' => $match['event_id'], 'occurrence_start' => $match['occurrence_start'], 'offset_minutes' => $match['offset_minutes']],
                ['due_at' => CarbonImmutable::parse($match['due_at']), 'dismissed_at' => $now],
            );
            $count++;
        }

        return $count;
    }

    private function withoutHandled(array $reminders): array
    {
        if ($reminders === []) {
            return [];
        }
        $handled = ReminderDelivery::query()
            ->whereIn('event_id', array_unique(array_column($reminders, 'event_id')))
            ->get(['event_id', 'occurrence_start', 'offset_minutes'])
            ->map(fn ($d) => $d->event_id.'|'.$d->occurrence_start.'|'.$d->offset_minutes)
            ->flip();

        return array_values(array_filter($reminders, fn ($r) => ! isset($handled[$r['event_id'].'|'.$r['occurrence_start'].'|'.$r['offset_minutes']])));
    }

    // The actual start (not the original), so moving an occurrence later makes its reminder pending again.
    private function key(array $occ): string
    {
        return $occ['all_day'] ? $occ['start_date'] : $occ['start'];
    }

    // All-day reminders count from midnight in the event's own zone (the zone it was created in).
    private function startOf(array $occ): CarbonImmutable
    {
        return $occ['all_day']
            ? CarbonImmutable::createFromFormat('!Y-m-d', $occ['start_date'], $occ['tzid'])->utc()
            : CarbonImmutable::parse($occ['start'])->utc();
    }
}
