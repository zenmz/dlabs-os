<?php

namespace App\Plugins\DCalendar\Support;

use App\Models\Setting;
use Illuminate\Support\Facades\Validator;

/** Owner preferences in Setting `dcalendar.preferences`; every field has a default so nothing needs configuring first. */
class Preferences
{
    public const KEY = 'dcalendar.preferences';

    public static function defaults(): array
    {
        $workday = ['start' => '09:00', 'end' => '17:00'];

        return [
            'timezone' => null,
            'detected_timezone' => null,
            'week_start' => null,
            'reminders' => ['timed' => [10], 'all_day' => [-540]],
            'working_hours' => ['0' => null, '1' => $workday, '2' => $workday, '3' => $workday, '4' => $workday, '5' => $workday, '6' => null],
            'hidden_sources' => [],
        ];
    }

    // The server has no browser: "follow this browser" uses the zone the window last reported.
    public function zone(): string
    {
        $prefs = $this->get();

        return $prefs['timezone'] ?? $prefs['detected_timezone'] ?? 'UTC';
    }

    public function get(): array
    {
        $stored = (array) (Setting::where('key', self::KEY)->value('value') ?? []);

        return array_replace(self::defaults(), array_intersect_key($stored, self::defaults()));
    }

    public function update(array $patch): array
    {
        $data = Validator::make($patch, [
            'timezone' => ['sometimes', 'nullable', 'timezone:all'],
            'detected_timezone' => ['sometimes', 'nullable', 'timezone:all'],
            'week_start' => ['sometimes', 'nullable', 'integer', 'between:0,6'],
            'reminders' => ['sometimes', 'array:timed,all_day'],
            'reminders.timed' => ['required_with:reminders', 'array', 'max:5'],
            'reminders.timed.*' => ['integer', 'between:0,'.ReminderScheduler::MAX_OFFSET_MINUTES],
            'reminders.all_day' => ['required_with:reminders', 'array', 'max:5'],
            'reminders.all_day.*' => ['integer', 'between:'.ReminderScheduler::MIN_ALL_DAY_OFFSET.','.ReminderScheduler::MAX_OFFSET_MINUTES],
            'working_hours' => ['sometimes', 'array:0,1,2,3,4,5,6', 'size:7'],
            'working_hours.*' => ['nullable', 'array:start,end'],
            'working_hours.*.start' => ['required_with:working_hours.*', 'date_format:H:i'],
            'working_hours.*.end' => ['required_with:working_hours.*', 'date_format:H:i', 'after:working_hours.*.start'],
            'hidden_sources' => ['sometimes', 'array', 'max:50'],
            'hidden_sources.*' => ['string', 'max:100'],
        ])->validate();

        $next = array_replace($this->get(), $data);
        Setting::updateOrCreate(['key' => self::KEY], ['value' => $next]);

        return $next;
    }
}
