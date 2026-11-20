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

test('truncate replaces COUNT with an UNTIL just before the split', function () {
    $split = CarbonImmutable::parse('2026-11-25T02:00:00Z');

    expect(Recurrence::truncate('FREQ=DAILY;COUNT=10', $split, false))->toBe('FREQ=DAILY;UNTIL=20261125T015959Z')
        ->and(Recurrence::truncate('FREQ=DAILY', CarbonImmutable::parse('2026-11-25', 'UTC'), true))->toBe('FREQ=DAILY;UNTIL=20261124');
});

test('unknown frequencies and malformed days are refused', function () {
    expect(fn () => Recurrence::toRrule(['freq' => 'hourly'], false, 'UTC'))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Recurrence::toRrule(['freq' => 'weekly', 'byday' => ['5MO']], false, 'UTC'))->toThrow(InvalidArgumentException::class);
});
