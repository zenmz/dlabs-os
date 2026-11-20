<?php

namespace App\Plugins\DCalendar\Support;

use Carbon\CarbonImmutable;
use Illuminate\Support\Facades\Validator;
use Illuminate\Validation\ValidationException;
use InvalidArgumentException;

/** Validates an event payload from the dialog and turns it into model attributes (UTC instants, exclusive end dates). */
class EventInput
{
    public static function rules(): array
    {
        return [
            'title' => ['required', 'string', 'max:255'],
            'notes' => ['nullable', 'string', 'max:10000'],
            'location' => ['nullable', 'string', 'max:255'],
            'all_day' => ['required', 'boolean'],
            'tzid' => ['required', 'timezone:all'],
            'start' => ['exclude_if:all_day,true', 'required', 'date_format:Y-m-d\TH:i'],
            'end' => ['exclude_if:all_day,true', 'required', 'date_format:Y-m-d\TH:i'],
            'start_date' => ['exclude_unless:all_day,true', 'required', 'date_format:Y-m-d'],
            'end_date' => ['exclude_unless:all_day,true', 'required', 'date_format:Y-m-d', 'after_or_equal:start_date'],
            'show_as' => ['sometimes', 'in:busy,focus,free'],
            'visibility' => ['sometimes', 'in:private,shared'],
            'project_ref' => ['exclude_unless:visibility,shared', 'required', 'array'],
            'project_ref.provider' => ['exclude_unless:visibility,shared', 'required', 'string', 'max:64'],
            'project_ref.uid' => ['exclude_unless:visibility,shared', 'required', 'string', 'max:191'],
            'project_ref.creator' => ['exclude_unless:visibility,shared', 'required', 'string', 'max:191'],
            'recurrence' => ['nullable', 'array'],
            'recurrence.freq' => ['required_with:recurrence', 'in:'.implode(',', Recurrence::FREQS)],
            'recurrence.interval' => ['nullable', 'integer', 'between:1,99'],
            'recurrence.byday' => ['nullable', 'array', 'max:7'],
            'recurrence.byday.*' => ['string', 'regex:'.Recurrence::BYDAY_PATTERN],
            'recurrence.bymonthday' => ['nullable', 'integer', 'between:1,31'],
            'recurrence.count' => ['nullable', 'integer', 'between:1,1000', 'prohibits:recurrence.until'],
            'recurrence.until' => ['nullable', 'date_format:Y-m-d'],
            'reminders' => ['sometimes', 'array', 'max:5'],
            'reminders.*' => ['integer', 'between:'.ReminderScheduler::MIN_ALL_DAY_OFFSET.','.ReminderScheduler::MAX_OFFSET_MINUTES],
        ];
    }

    /** @return array{attributes: array<string,mixed>, reminders: list<int>|null} */
    public static function validate(array $payload, SharedProjects $projects): array
    {
        $data = Validator::make($payload, self::rules())->validate();

        $allDay = (bool) $data['all_day'];
        $attributes = [
            'title' => $data['title'],
            'notes' => $data['notes'] ?? null,
            'location' => $data['location'] ?? null,
            'all_day' => $allDay,
            'tzid' => $data['tzid'],
            'show_as' => $data['show_as'] ?? 'busy',
            'visibility' => $data['visibility'] ?? 'private',
            'project_provider' => null,
            'project_uid' => null,
            'project_creator' => null,
        ];

        if ($allDay) {
            $attributes += [
                'start_date' => $data['start_date'],
                'end_date' => CarbonImmutable::createFromFormat('!Y-m-d', $data['end_date'], 'UTC')->addDay()->toDateString(),
                'starts_at' => null,
                'ends_at' => null,
            ];
        } else {
            $start = CarbonImmutable::createFromFormat('Y-m-d\TH:i', $data['start'], $data['tzid'])->utc();
            $end = CarbonImmutable::createFromFormat('Y-m-d\TH:i', $data['end'], $data['tzid'])->utc();
            if ($end->lte($start)) {
                throw ValidationException::withMessages(['end' => __('dcalendar::errors.end_before_start')]);
            }
            $attributes += ['starts_at' => $start, 'ends_at' => $end, 'start_date' => null, 'end_date' => null];
        }

        if ($attributes['visibility'] === 'shared') {
            if (! $projects->contains($data['project_ref'])) {
                throw ValidationException::withMessages(['project_ref' => __('dcalendar::errors.project_not_shared')]);
            }
            $attributes['project_provider'] = $data['project_ref']['provider'];
            $attributes['project_uid'] = $data['project_ref']['uid'];
            $attributes['project_creator'] = $data['project_ref']['creator'];
        }

        try {
            $attributes['rrule'] = empty($data['recurrence'])
                ? null
                : Recurrence::toRrule($data['recurrence'], $allDay, $data['tzid']);
        } catch (InvalidArgumentException) {
            throw ValidationException::withMessages(['recurrence' => __('dcalendar::errors.invalid_recurrence')]);
        }

        $reminders = array_key_exists('reminders', $data)
            ? array_values(array_unique(array_map('intval', $data['reminders'])))
            : null;
        // a negative offset (after midnight) only makes sense for all-day events
        if (! $allDay && $reminders !== null && min([0, ...$reminders]) < 0) {
            throw ValidationException::withMessages(['reminders' => __('dcalendar::errors.reminder_after_start')]);
        }

        return ['attributes' => $attributes, 'reminders' => $reminders];
    }
}
