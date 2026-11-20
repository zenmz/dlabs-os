<?php

use App\Plugins\DCalendar\Models\Event;

const DCAL_API = '/api/plugins/dcalendar';

function dcalPayload(array $over = []): array
{
    return array_replace([
        'title' => 'Standup',
        'all_day' => false,
        'tzid' => 'Asia/Jakarta',
        'start' => '2026-11-24T10:00',
        'end' => '2026-11-24T10:30',
    ], $over);
}

function dcalWeek(string $from = '2026-11-22T17:00:00Z', string $to = '2026-11-29T17:00:00Z'): array
{
    return test()->getJson(DCAL_API."/events?from=$from&to=$to")->assertOk()->json('occurrences');
}

test('a title and times are enough; defaults are busy, private, and the default reminder', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload())->assertCreated();

    $e = Event::with('reminders')->sole();
    expect($e->show_as)->toBe('busy')
        ->and($e->visibility)->toBe('private')
        ->and($e->starts_at->format('Y-m-d\TH:i\Z'))->toBe('2026-11-24T03:00Z')
        ->and($e->reminders->pluck('offset_minutes')->all())->toBe([10]);
});

test('an empty title or an end before the start is rejected', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['title' => '']))->assertUnprocessable()->assertJsonValidationErrors('title');
    $this->postJson(DCAL_API.'/events', dcalPayload(['end' => '2026-11-24T09:00']))->assertUnprocessable()->assertJsonValidationErrors('end');
    expect(Event::count())->toBe(0);
});

test('an all-day range is sent inclusive and stored with an exclusive end', function () {
    $this->postJson(DCAL_API.'/events', ['title' => 'Trip', 'all_day' => true, 'tzid' => 'UTC', 'start_date' => '2026-11-20', 'end_date' => '2026-11-22'])->assertCreated();

    $e = Event::sole();
    expect($e->start_date->toDateString())->toBe('2026-11-20')
        ->and($e->end_date->toDateString())->toBe('2026-11-23')
        ->and($e->starts_at)->toBeNull();
});

test('sharing is refused while the owner has no shared project', function () {
    $this->getJson(DCAL_API.'/projects')->assertOk()->assertExactJson(['projects' => []]);
    $this->postJson(DCAL_API.'/events', dcalPayload([
        'visibility' => 'shared',
        'project_ref' => ['provider' => 'dproject', 'uid' => 'p1', 'creator' => 'abc'],
    ]))->assertUnprocessable()->assertJsonValidationErrors('project_ref');
});

test('recurrence: moving one occurrence leaves the rest of the series', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => ['freq' => 'weekly', 'byday' => ['MO', 'WE', 'FR']]]))->assertCreated();
    $e = Event::sole();

    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['start' => '2026-11-25T11:00', 'end' => '2026-11-25T12:00', 'recurrence' => ['freq' => 'weekly', 'byday' => ['MO', 'WE', 'FR']], 'scope' => 'this', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    expect(array_column(dcalWeek(), 'start'))->toBe(['2026-11-23T02:00:00Z', '2026-11-25T04:00:00Z', '2026-11-27T02:00:00Z'])
        ->and(array_column(dcalWeek('2026-11-29T17:00:00Z', '2026-12-06T17:00:00Z'), 'start'))->toContain('2026-12-02T02:00:00Z');
});

test('recurrence: deleting this and following keeps earlier occurrences only', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => ['freq' => 'daily', 'count' => 10]]))->assertCreated();
    $e = Event::sole();

    $this->deleteJson(DCAL_API."/events/{$e->id}", ['scope' => 'following', 'original_start' => '2026-11-25T02:00:00Z'])->assertOk();

    expect(array_column(dcalWeek('2026-11-20T00:00:00Z', '2026-12-10T00:00:00Z'), 'start'))->toBe(['2026-11-23T02:00:00Z', '2026-11-24T02:00:00Z']);
});

test('recurrence: deleting one occurrence cancels only that one', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => ['freq' => 'daily', 'count' => 3]]))->assertCreated();
    $e = Event::sole();

    $this->deleteJson(DCAL_API."/events/{$e->id}", ['scope' => 'this', 'original_start' => '2026-11-24T02:00:00Z'])->assertOk();

    expect(array_column(dcalWeek(), 'start'))->toBe(['2026-11-23T02:00:00Z', '2026-11-25T02:00:00Z']);
});

test('recurrence: editing this and following splits the series', function () {
    $rule = ['freq' => 'daily', 'count' => 5];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();

    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['title' => 'Later', 'start' => '2026-11-25T13:00', 'end' => '2026-11-25T14:00', 'recurrence' => ['freq' => 'daily'], 'scope' => 'following', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    $week = collect(dcalWeek('2026-11-22T17:00:00Z', '2026-11-27T17:00:00Z'));
    expect($week->pluck('title')->all())->toBe(['Standup', 'Standup', 'Later', 'Later', 'Later'])
        ->and($week->pluck('start')->all())->toBe(['2026-11-23T02:00:00Z', '2026-11-24T02:00:00Z', '2026-11-25T06:00:00Z', '2026-11-26T06:00:00Z', '2026-11-27T06:00:00Z'])
        ->and(Event::count())->toBe(2);
});

test('recurrence: editing all with a dragged occurrence shifts the series by the same delta', function () {
    $rule = ['freq' => 'daily'];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();

    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['start' => '2026-11-25T10:00', 'end' => '2026-11-25T11:30', 'recurrence' => $rule, 'scope' => 'all', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    $first = dcalWeek()[0];
    expect($first['start'])->toBe('2026-11-23T03:00:00Z')->and($first['end'])->toBe('2026-11-23T04:30:00Z');
});

test('a single event is deleted outright and scope is ignored', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload())->assertCreated();

    $this->deleteJson(DCAL_API.'/events/'.Event::sole()->id, ['scope' => 'this', 'original_start' => 'x'])->assertOk();

    expect(Event::count())->toBe(0);
});

test('a scoped edit needs a valid occurrence key', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['recurrence' => ['freq' => 'daily']]))->assertCreated();

    $this->deleteJson(DCAL_API.'/events/'.Event::sole()->id, ['scope' => 'this'])->assertUnprocessable()->assertJsonValidationErrors('original_start');
});

test('the range is required and bounded', function () {
    $this->getJson(DCAL_API.'/events')->assertUnprocessable();
    $this->getJson(DCAL_API.'/events?from=2026-01-01&to=2028-01-01')->assertUnprocessable()->assertJsonPath('key', 'dcalendar::errors.range_too_long');
});

test('an invalid recurrence is rejected', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['recurrence' => ['freq' => 'hourly']]))->assertUnprocessable()->assertJsonValidationErrors('recurrence.freq');
    $this->postJson(DCAL_API.'/events', dcalPayload(['recurrence' => ['freq' => 'weekly', 'byday' => ['XX']]]))->assertUnprocessable();
    $this->postJson(DCAL_API.'/events', dcalPayload(['recurrence' => ['freq' => 'daily', 'count' => 3, 'until' => '2026-12-01']]))->assertUnprocessable();
});

test('review: a title-only edit of all events from a moved occurrence does not shift the series', function () {
    $rule = ['freq' => 'daily'];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();
    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['start' => '2026-11-25T13:00', 'end' => '2026-11-25T14:00', 'recurrence' => $rule, 'scope' => 'this', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['title' => 'Renamed', 'start' => '2026-11-25T13:00', 'end' => '2026-11-25T14:00', 'recurrence' => $rule, 'scope' => 'all', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    $first = dcalWeek()[0];
    expect($first['start'])->toBe('2026-11-23T02:00:00Z')->and($first['title'])->toBe('Renamed');
});

test('review: editing following after a split shows the right end date and no duplicate', function () {
    $rule = ['freq' => 'daily'];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();
    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['title' => 'Later', 'start' => '2026-11-25T09:00', 'end' => '2026-11-25T10:00', 'recurrence' => $rule, 'scope' => 'following', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    $head = collect(dcalWeek())->firstWhere('title', 'Standup');
    expect($head['recurrence']['until'])->toBe('2026-11-24');

    // saving the head unchanged (as the dialog would) must not bring back 25 Nov
    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $head['recurrence'], 'scope' => 'all', 'original_start' => '2026-11-23T02:00:00Z']))->assertOk();
    $on25 = collect(dcalWeek())->filter(fn ($o) => str_starts_with($o['start'], '2026-11-25'));
    expect($on25->pluck('title')->all())->toBe(['Later']);
});

test('review: a numbered weekday with a weekly rule is a 422, not a 500', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['recurrence' => ['freq' => 'weekly', 'byday' => ['1MO']]]))
        ->assertUnprocessable()->assertJsonValidationErrors('recurrence');
});

test('review: one broken stored rule does not break the list', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload())->assertCreated();
    $this->postJson(DCAL_API.'/events', dcalPayload(['title' => 'Bad', 'recurrence' => ['freq' => 'daily']]))->assertCreated();
    Event::where('title', 'Bad')->update(['rrule' => 'FREQ=WEEKLY;BYDAY=1MO']);

    expect(array_column(dcalWeek(), 'title'))->toBe(['Standup']);
});

test('review: editing following keeps the total COUNT across both parts', function () {
    $rule = ['freq' => 'daily', 'count' => 5];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();

    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['title' => 'Later', 'start' => '2026-11-25T09:00', 'end' => '2026-11-25T10:00', 'recurrence' => $rule, 'scope' => 'following', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    expect(dcalWeek('2026-11-20T00:00:00Z', '2026-12-10T00:00:00Z'))->toHaveCount(5);
});

test('review: moving all events from Monday to Tuesday keeps a weekly pattern on Tuesdays', function () {
    $rule = ['freq' => 'weekly', 'byday' => ['MO']];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();

    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['start' => '2026-11-24T09:00', 'end' => '2026-11-24T10:00', 'recurrence' => $rule, 'scope' => 'all', 'original_start' => '2026-11-23T02:00:00Z']))->assertOk();

    expect(array_column(dcalWeek('2026-11-22T17:00:00Z', '2026-12-06T17:00:00Z'), 'start'))->toBe(['2026-11-24T02:00:00Z', '2026-12-01T02:00:00Z'])
        ->and($e->fresh()->rrule)->toBe('FREQ=WEEKLY;BYDAY=TU');
});

test('review: switching one occurrence between all-day and timed is refused', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => ['freq' => 'daily']]))->assertCreated();

    $this->putJson(DCAL_API.'/events/'.Event::sole()->id, ['title' => 'X', 'all_day' => true, 'tzid' => 'Asia/Jakarta', 'start_date' => '2026-11-24', 'end_date' => '2026-11-24', 'scope' => 'this', 'original_start' => '2026-11-24T02:00:00Z'])
        ->assertUnprocessable()->assertJsonValidationErrors('all_day');
});

test('review: an occurrence key that is not part of the series is refused', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => ['freq' => 'daily']]))->assertCreated();

    $this->deleteJson(DCAL_API.'/events/'.Event::sole()->id, ['scope' => 'this', 'original_start' => '2026-11-24T05:00:00Z'])
        ->assertUnprocessable()->assertJsonValidationErrors('original_start');
});

test('review: a timed reminder after the start is refused', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['reminders' => [-30]]))->assertUnprocessable()->assertJsonValidationErrors('reminders');
});

test('review 2: moving all events of a numbered-weekday rule to another day is refused with a clear reason', function () {
    $rule = ['freq' => 'monthly', 'byday' => ['4MO']];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();

    $this->putJson(DCAL_API.'/events/'.Event::sole()->id, dcalPayload(['start' => '2026-11-24T09:00', 'end' => '2026-11-24T10:00', 'recurrence' => $rule, 'scope' => 'all', 'original_start' => '2026-11-23T02:00:00Z']))
        ->assertUnprocessable()->assertJsonValidationErrors('start');
});

test('review 2: an occurrence whose wall time falls in a DST gap can still be deleted', function () {
    $this->postJson(DCAL_API.'/events', dcalPayload(['tzid' => 'America/New_York', 'start' => '2027-03-12T02:30', 'end' => '2027-03-12T03:00', 'recurrence' => ['freq' => 'daily', 'count' => 5]]))->assertCreated();
    $occ = collect(dcalWeek('2027-03-14T00:00:00Z', '2027-03-15T00:00:00Z'))->first();

    $this->deleteJson(DCAL_API.'/events/'.Event::sole()->id, ['scope' => 'this', 'original_start' => $occ['original_start']])->assertOk();

    expect(dcalWeek('2027-03-14T00:00:00Z', '2027-03-15T00:00:00Z'))->toBe([]);
});

test('review 2: a moved occurrence keeps following series text edits', function () {
    $rule = ['freq' => 'daily'];
    $this->postJson(DCAL_API.'/events', dcalPayload(['start' => '2026-11-23T09:00', 'end' => '2026-11-23T10:00', 'recurrence' => $rule]))->assertCreated();
    $e = Event::sole();
    $this->putJson(DCAL_API."/events/{$e->id}", dcalPayload(['start' => '2026-11-25T13:00', 'end' => '2026-11-25T14:00', 'recurrence' => $rule, 'scope' => 'this', 'original_start' => '2026-11-25T02:00:00Z']))->assertOk();

    $e->update(['title' => 'Renamed']);

    $moved = collect(dcalWeek())->firstWhere('start', '2026-11-25T06:00:00Z');
    expect($moved['title'])->toBe('Renamed');
});
