<?php

namespace App\Plugins\DCalendar\Support;

use App\Plugins\DCalendar\Models\Event;
use Carbon\CarbonImmutable;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

/** Applies create/update/delete with the three recurring scopes: this occurrence, this and following, all. */
class EventWriter
{
    public const SCOPES = ['this', 'following', 'all'];

    public function __construct(private OccurrenceExpander $expander) {}

    public function create(array $attributes, ?array $reminders, array $defaultReminders = []): Event
    {
        return DB::transaction(function () use ($attributes, $reminders, $defaultReminders) {
            $event = Event::create($attributes);
            $this->syncReminders($event, $reminders ?? $defaultReminders);

            return $event;
        });
    }

    public function update(Event $event, array $attributes, ?array $reminders, string $scope, ?string $originalStart): Event
    {
        if (! $event->rrule) {
            $scope = 'all';
            $originalStart = null;
        }
        $this->assertOccurrence($event, $scope, $originalStart);

        return DB::transaction(function () use ($event, $attributes, $reminders, $scope, $originalStart) {
            return match ($scope) {
                'this' => $this->updateThis($event, $attributes, $originalStart),
                'following' => $this->updateFollowing($event, $attributes, $reminders, $originalStart),
                default => $this->updateAll($event, $attributes, $reminders, $originalStart),
            };
        });
    }

    public function delete(Event $event, string $scope, ?string $originalStart): void
    {
        if (! $event->rrule) {
            $event->delete();

            return;
        }
        $this->assertOccurrence($event, $scope, $originalStart);

        DB::transaction(function () use ($event, $scope, $originalStart) {
            if ($scope === 'this') {
                $event->exceptions()->updateOrCreate(['original_start' => $originalStart], ['cancelled' => true]);

                return;
            }
            if ($scope === 'following' && ! $this->isFirst($event, $originalStart)) {
                $this->truncateBefore($event, $originalStart);

                return;
            }
            $event->delete();
        });
    }

    private function updateThis(Event $event, array $a, string $originalStart): Event
    {
        $event->exceptions()->updateOrCreate(['original_start' => $originalStart], [
            'cancelled' => false,
            'title' => $a['title'],
            'notes' => $a['notes'],
            'location' => $a['location'],
            'starts_at' => $event->all_day ? null : $a['starts_at'],
            'ends_at' => $event->all_day ? null : $a['ends_at'],
            'start_date' => $event->all_day ? $a['start_date'] : null,
            'end_date' => $event->all_day ? $a['end_date'] : null,
        ]);

        return $event;
    }

    private function updateFollowing(Event $event, array $a, ?array $reminders, string $originalStart): Event
    {
        if ($this->isFirst($event, $originalStart)) {
            return $this->updateAll($event, $a, $reminders, $originalStart);
        }
        $this->truncateBefore($event, $originalStart);

        $next = Event::create($a);
        $this->syncReminders($next, $reminders ?? $event->reminders->pluck('offset_minutes')->all());

        return $next;
    }

    // The payload carries the edited occurrence's times; the series moves by the same delta so its first date stays put.
    private function updateAll(Event $event, array $a, ?array $reminders, ?string $originalStart): Event
    {
        $before = [$event->rrule, $event->all_day, $event->starts_at, $event->ends_at, $event->start_date, $event->end_date];

        if ($event->rrule && $originalStart !== null && $a['all_day'] === $event->all_day) {
            $occurrence = $this->expander->startFromKey($event, $originalStart);
            if ($event->all_day) {
                $newStart = CarbonImmutable::createFromFormat('!Y-m-d', $a['start_date'], 'UTC');
                $days = (int) $occurrence->diffInDays($newStart, false);
                $length = (int) $newStart->diffInDays(CarbonImmutable::createFromFormat('!Y-m-d', $a['end_date'], 'UTC'));
                $start = $event->start_date->addDays($days);
                $a['start_date'] = $start->toDateString();
                $a['end_date'] = $start->addDays($length)->toDateString();
            } else {
                $delta = (int) $occurrence->diffInSeconds($a['starts_at'], false);
                $length = (int) $a['starts_at']->diffInSeconds($a['ends_at']);
                $a['starts_at'] = $event->starts_at->addSeconds($delta);
                $a['ends_at'] = $a['starts_at']->addSeconds($length);
            }
        }

        $event->fill($a)->save();
        $after = [$event->rrule, $event->all_day, $event->starts_at, $event->ends_at, $event->start_date, $event->end_date];
        // exception keys are original start instants; once the series timing changes they no longer match anything
        if ($before != $after) {
            $event->exceptions()->delete();
        }
        if ($reminders !== null) {
            $this->syncReminders($event, $reminders);
        }

        return $event->refresh();
    }

    private function truncateBefore(Event $event, string $originalStart): void
    {
        $split = $this->expander->startFromKey($event, $originalStart);
        $event->rrule = Recurrence::truncate($event->rrule, $split, $event->all_day);
        $event->save();
        $event->exceptions()->where('original_start', '>=', $originalStart)->delete();
    }

    private function isFirst(Event $event, string $originalStart): bool
    {
        return $originalStart === $this->expander->key($event, $this->expander->seriesStart($event));
    }

    private function assertOccurrence(Event $event, string $scope, ?string $originalStart): void
    {
        if ($scope === 'all' && $originalStart === null) {
            return;
        }
        $valid = $originalStart !== null && (
            $event->all_day
                ? (bool) preg_match('/^\d{4}-\d{2}-\d{2}$/', $originalStart)
                : (bool) preg_match('/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/', $originalStart)
        );
        if (! $valid) {
            throw ValidationException::withMessages(['original_start' => __('dcalendar::errors.invalid_occurrence')]);
        }
    }

    private function syncReminders(Event $event, array $offsets): void
    {
        $event->reminders()->delete();
        foreach (array_values(array_unique($offsets)) as $offset) {
            $event->reminders()->create(['offset_minutes' => (int) $offset]);
        }
    }
}
