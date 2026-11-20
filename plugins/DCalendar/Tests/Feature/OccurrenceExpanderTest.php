<?php

use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Support\OccurrenceExpander;
use App\Plugins\DCalendar\Support\Recurrence;
use Carbon\CarbonImmutable;

function dcalTimed(string $tz, string $localStart, int $minutes, ?string $rrule = null): Event
{
    $start = CarbonImmutable::parse($localStart, $tz)->utc();

    return Event::create([
        'title' => 'T', 'all_day' => false, 'tzid' => $tz, 'rrule' => $rrule,
        'starts_at' => $start, 'ends_at' => $start->addMinutes($minutes),
    ]);
}

function dcalExpand(string $from, string $to): array
{
    return app(OccurrenceExpander::class)->between(CarbonImmutable::parse($from, 'UTC'), CarbonImmutable::parse($to, 'UTC'));
}

test('weekly BYDAY yields the chosen weekdays at the same local time', function () {
    dcalTimed('Asia/Jakarta', '2026-11-16 09:00', 60, 'FREQ=WEEKLY;BYDAY=MO,WE,FR');

    $starts = array_column(dcalExpand('2026-11-15T17:00:00Z', '2026-11-22T17:00:00Z'), 'start');

    expect($starts)->toBe(['2026-11-16T02:00:00Z', '2026-11-18T02:00:00Z', '2026-11-20T02:00:00Z']);
});

test('daily recurrence keeps 09:00 local across the end of DST in Amsterdam', function () {
    dcalTimed('Europe/Amsterdam', '2026-10-20 09:00', 30, 'FREQ=DAILY');

    $byDay = collect(dcalExpand('2026-10-24T00:00:00Z', '2026-10-27T00:00:00Z'))->pluck('start')->all();

    expect($byDay)->toBe(['2026-10-24T07:00:00Z', '2026-10-25T08:00:00Z', '2026-10-26T08:00:00Z']);
});

test('weekly recurrence keeps 09:00 local across the start of DST in New York', function () {
    dcalTimed('America/New_York', '2027-03-01 09:00', 60, 'FREQ=WEEKLY');

    $starts = array_column(dcalExpand('2027-03-01T00:00:00Z', '2027-03-16T00:00:00Z'), 'start');

    expect($starts)->toBe(['2027-03-01T14:00:00Z', '2027-03-08T14:00:00Z', '2027-03-15T13:00:00Z']);
});

test('monthly on day 31 skips months without a 31st', function () {
    dcalTimed('UTC', '2026-01-31 10:00', 60, 'FREQ=MONTHLY;BYMONTHDAY=31');

    $months = collect(dcalExpand('2026-01-01T00:00:00Z', '2026-06-01T00:00:00Z'))->map(fn ($o) => substr($o['start'], 0, 7))->all();

    expect($months)->toBe(['2026-01', '2026-03', '2026-05']);
});

test('an endless rule expands only inside the requested range', function () {
    dcalTimed('UTC', '2020-01-01 08:00', 15, 'FREQ=DAILY');

    expect(dcalExpand('2026-01-01T00:00:00Z', '2027-01-01T00:00:00Z'))->toHaveCount(365);
});

test('an occurrence that started before the range but still runs is included', function () {
    dcalTimed('UTC', '2026-11-20 23:00', 120);

    expect(dcalExpand('2026-11-21T00:00:00Z', '2026-11-22T00:00:00Z'))->toHaveCount(1);
});

test('all-day events are dates without a zone and use an exclusive end', function () {
    Event::create(['title' => 'Trip', 'all_day' => true, 'tzid' => 'Asia/Jakarta', 'start_date' => '2026-11-20', 'end_date' => '2026-11-23']);

    $occ = dcalExpand('2026-11-22T00:00:00Z', '2026-11-23T00:00:00Z');
    expect($occ)->toHaveCount(1)
        ->and($occ[0]['start_date'])->toBe('2026-11-20')
        ->and($occ[0]['end_date'])->toBe('2026-11-23')
        ->and(dcalExpand('2026-11-23T00:00:00Z', '2026-11-24T00:00:00Z'))->toBe([]);
});

test('an UNTIL date keeps the occurrence on that local day', function () {
    $e = dcalTimed('Asia/Jakarta', '2026-11-16 20:00', 60, Recurrence::toRrule(['freq' => 'daily', 'until' => '2026-11-18'], false, 'Asia/Jakarta'));

    expect(dcalExpand('2026-11-15T00:00:00Z', '2026-11-25T00:00:00Z'))->toHaveCount(3);
});
