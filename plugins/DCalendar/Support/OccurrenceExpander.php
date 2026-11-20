<?php

namespace App\Plugins\DCalendar\Support;

use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Models\EventException;
use Carbon\CarbonImmutable;
use DateTimeInterface;
use RRule\RRule;

/** Expands events into concrete occurrences overlapping [from, to); recurrence runs in the event's own zone so wall-clock time survives DST. */
class OccurrenceExpander
{
    public const MAX_PER_EVENT = 1000;

    /** @return list<array<string,mixed>> sorted by start */
    public function between(CarbonImmutable $from, CarbonImmutable $to): array
    {
        $from = $from->utc();
        $to = $to->utc();
        $toDate = $to->toDateString();

        $events = Event::query()
            ->with(['exceptions', 'reminders'])
            ->where(function ($q) use ($to, $toDate) {
                $q->whereNotNull('rrule')
                    ->orWhere(fn ($q) => $q->where('all_day', false)->where('starts_at', '<', $to))
                    ->orWhere(fn ($q) => $q->where('all_day', true)->where('start_date', '<=', $toDate));
            })
            ->get();

        $out = [];
        foreach ($events as $event) {
            array_push($out, ...$this->forEvent($event, $from, $to));
        }
        usort($out, fn ($a, $b) => strcmp($a['sort'], $b['sort']));

        return array_map(function ($o) {
            unset($o['sort']);

            return $o;
        }, $out);
    }

    /** @return list<array<string,mixed>> */
    public function forEvent(Event $event, CarbonImmutable $from, CarbonImmutable $to): array
    {
        $exceptions = $event->exceptions->keyBy('original_start');
        $starts = $event->rrule ? $this->recurringStarts($event, $from, $to) : [$this->seriesStart($event)];

        $out = [];
        $seen = [];
        foreach ($starts as $start) {
            $key = $this->key($event, $start);
            $seen[$key] = true;
            $occ = $this->build($event, $start, $exceptions->get($key));
            if ($occ !== null && $this->overlaps($occ, $from, $to)) {
                $out[] = $occ;
            }
        }
        // a "this occurrence" move can carry an occurrence from outside the expanded window into it
        foreach ($exceptions as $key => $ex) {
            if (isset($seen[$key]) || $ex->cancelled) {
                continue;
            }
            $occ = $this->build($event, $this->startFromKey($event, $key), $ex);
            if ($occ !== null && $this->overlaps($occ, $from, $to)) {
                $out[] = $occ;
            }
        }

        return $out;
    }

    public function key(Event $event, CarbonImmutable $start): string
    {
        return $event->all_day ? $start->toDateString() : $start->utc()->format('Y-m-d\TH:i:s\Z');
    }

    public function startFromKey(Event $event, string $key): CarbonImmutable
    {
        return $event->all_day
            ? CarbonImmutable::createFromFormat('!Y-m-d', $key, 'UTC')
            : CarbonImmutable::createFromFormat('Y-m-d\TH:i:s\Z', $key, 'UTC');
    }

    public function seriesStart(Event $event): CarbonImmutable
    {
        return $event->all_day
            ? CarbonImmutable::createFromFormat('!Y-m-d', $event->start_date->toDateString(), 'UTC')
            : $event->starts_at->utc();
    }

    /** @return list<CarbonImmutable> */
    private function recurringStarts(Event $event, CarbonImmutable $from, CarbonImmutable $to): array
    {
        $start = $this->seriesStart($event);
        $dtstart = $event->all_day ? $start : $start->setTimezone($event->tzid);
        $length = $this->lengthSeconds($event);

        $parts = Recurrence::parse($event->rrule);
        $parts['DTSTART'] = $dtstart->toDateTime();
        $rule = new RRule($parts);

        $begin = $from->subSeconds($length)->setTimezone($dtstart->getTimezone());
        $end = $to->setTimezone($dtstart->getTimezone());

        return array_map(
            fn (DateTimeInterface $d) => CarbonImmutable::instance($d)->utc(),
            $rule->getOccurrencesBetween($begin->toDateTime(), $end->toDateTime(), self::MAX_PER_EVENT)
        );
    }

    private function lengthSeconds(Event $event): int
    {
        return $event->all_day
            ? $event->start_date->diffInDays($event->end_date) * 86400
            : (int) $event->starts_at->diffInSeconds($event->ends_at);
    }

    /** @return array<string,mixed>|null */
    private function build(Event $event, CarbonImmutable $start, ?EventException $ex): ?array
    {
        if ($ex?->cancelled) {
            return null;
        }
        $key = $this->key($event, $start);
        $length = $this->lengthSeconds($event);

        $base = [
            'id' => $event->id.':'.$key,
            'event_id' => $event->id,
            'uuid' => $event->uuid,
            'original_start' => $key,
            'title' => $ex?->title ?? $event->title,
            'notes' => $ex?->notes ?? $event->notes,
            'location' => $ex?->location ?? $event->location,
            'all_day' => $event->all_day,
            'tzid' => $event->tzid,
            'show_as' => $event->show_as,
            'visibility' => $event->visibility,
            'project_ref' => $event->projectRef(),
            'recurring' => $event->rrule !== null,
            'recurrence' => Recurrence::fromRrule($event->rrule, $event->all_day, $event->tzid),
            'reminders' => $event->reminders->pluck('offset_minutes')->sort()->values()->all(),
            'modified' => $ex !== null,
        ];

        if ($event->all_day) {
            $s = $ex?->start_date ?? $start;
            $e = $ex?->end_date ?? $start->addSeconds($length);

            return $base + [
                'start_date' => $s->toDateString(),
                'end_date' => $e->toDateString(),
                'sort' => $s->toDateString().'T00',
            ];
        }

        $s = ($ex?->starts_at ?? $start)->utc();
        $e = ($ex?->ends_at ?? $start->addSeconds($length))->utc();

        return $base + [
            'start' => $s->format('Y-m-d\TH:i:s\Z'),
            'end' => $e->format('Y-m-d\TH:i:s\Z'),
            'sort' => $s->format('Y-m-d\TH:i:s'),
        ];
    }

    // All-day events count by date: a zone-free date range against the UTC query dates.
    private function overlaps(array $occ, CarbonImmutable $from, CarbonImmutable $to): bool
    {
        if ($occ['all_day']) {
            $lastDate = $to->eq($to->startOfDay()) ? $to->subDay()->toDateString() : $to->toDateString();

            return $occ['start_date'] <= $lastDate && $occ['end_date'] > $from->toDateString();
        }

        return $occ['start'] < $to->format('Y-m-d\TH:i:s\Z') && $occ['end'] > $from->format('Y-m-d\TH:i:s\Z');
    }
}
