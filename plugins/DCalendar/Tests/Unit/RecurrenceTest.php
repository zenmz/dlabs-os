<?php

use App\Plugins\DCalendar\Support\Recurrence;
use Carbon\CarbonImmutable;

test('structured recurrence round-trips through RRULE', function () {
    $r = ['freq' => 'weekly', 'interval' => 2, 'byday' => ['MO', 'FR'], 'until' => '2026-12-31'];
    $rule = Recurrence::toRrule($r, false, 'Asia/Jakarta');

    expect($rule)->toBe('FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;UNTIL=20261231T165959Z')
        ->and(Recurrence::fromRrule($rule, false, 'Asia/Jakarta'))->toMatchArray(['freq' => 'weekly', 'interval' => 2, 'byday' => ['MO', 'FR'], 'until' => '2026-12-31']);
});

test('nth weekday and all-day UNTIL are supported', function () {
    expect(Recurrence::toRrule(['freq' => 'monthly', 'byday' => ['-1FR']], true, 'UTC'))->toBe('FREQ=MONTHLY;BYDAY=-1FR')
        ->and(Recurrence::toRrule(['freq' => 'daily', 'until' => '2026-12-01'], true, 'UTC'))->toBe('FREQ=DAILY;UNTIL=20261201');
});

test('truncate ends at the close of the previous local day and drops COUNT', function () {
    $split = CarbonImmutable::parse('2026-11-25T02:00:00Z');

    expect(Recurrence::truncate('FREQ=DAILY;COUNT=10', $split, false, 'Asia/Jakarta'))->toBe('FREQ=DAILY;UNTIL=20261124T165959Z')
        ->and(Recurrence::truncate('FREQ=DAILY', CarbonImmutable::parse('2026-11-25', 'UTC'), true, 'UTC'))->toBe('FREQ=DAILY;UNTIL=20261124');
});

test('a truncated rule reads back with the day before the split as its end', function () {
    $split = CarbonImmutable::parse('2026-11-25T02:00:00Z');
    $rule = Recurrence::truncate('FREQ=DAILY', $split, false, 'Asia/Jakarta');
    $structured = Recurrence::fromRrule($rule, false, 'Asia/Jakarta');

    expect($structured['until'])->toBe('2026-11-24')
        ->and(Recurrence::toRrule($structured, false, 'Asia/Jakarta'))->toBe($rule);
});

test('numbered weekdays are refused for daily and weekly rules', function () {
    expect(fn () => Recurrence::toRrule(['freq' => 'weekly', 'byday' => ['1MO']], false, 'UTC'))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Recurrence::toRrule(['freq' => 'daily', 'byday' => ['-1FR']], false, 'UTC'))->toThrow(InvalidArgumentException::class)
        ->and(Recurrence::toRrule(['freq' => 'monthly', 'byday' => ['1MO']], false, 'UTC'))->toBe('FREQ=MONTHLY;BYDAY=1MO');
});

test('shifting days rotates plain weekdays only', function () {
    expect(Recurrence::shiftDays('FREQ=WEEKLY;BYDAY=MO,FR', 1))->toBe('FREQ=WEEKLY;BYDAY=TU,SA')
        ->and(Recurrence::shiftDays('FREQ=WEEKLY;BYDAY=SU', -1))->toBe('FREQ=WEEKLY;BYDAY=SA')
        ->and(Recurrence::shiftDays('FREQ=DAILY', 3))->toBe('FREQ=DAILY')
        ->and(Recurrence::canShiftDays('FREQ=MONTHLY;BYDAY=-1FR'))->toBeFalse()
        ->and(Recurrence::canShiftDays('FREQ=MONTHLY;BYMONTHDAY=31'))->toBeFalse()
        ->and(fn () => Recurrence::shiftDays('FREQ=MONTHLY;BYMONTHDAY=31', 1))->toThrow(InvalidArgumentException::class);
});

test('unknown frequencies and malformed days are refused', function () {
    expect(fn () => Recurrence::toRrule(['freq' => 'hourly'], false, 'UTC'))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Recurrence::toRrule(['freq' => 'weekly', 'byday' => ['5MO']], false, 'UTC'))->toThrow(InvalidArgumentException::class);
});
