<?php

use App\Plugins\DCalendar\Models\Event;
use Carbon\Carbon;
use Carbon\CarbonImmutable;

const DCAL_REM = '/api/plugins/dcalendar';

function dcalAt(string $iso): void
{
    CarbonImmutable::setTestNow(CarbonImmutable::parse($iso));
    Carbon::setTestNow(Carbon::parse($iso));
}

function dcalEvent(array $over = []): Event
{
    test()->postJson(DCAL_REM.'/events', array_replace([
        'title' => 'Review', 'all_day' => false, 'tzid' => 'Asia/Jakarta',
        'start' => '2026-11-24T14:00', 'end' => '2026-11-24T15:00', 'reminders' => [10],
    ], $over))->assertCreated();

    return Event::latest('id')->first();
}

afterEach(function () {
    CarbonImmutable::setTestNow();
    Carbon::setTestNow();
});

test('a reminder becomes upcoming and is claimed exactly once', function () {
    dcalAt('2026-11-24T05:00:00Z');
    $e = dcalEvent();

    $res = $this->getJson(DCAL_REM.'/reminders/upcoming?horizon=120')->assertOk();
    expect($res->json('server_now'))->toBe('2026-11-24T05:00:00.000Z');
    $up = $res->json('reminders');
    expect($up)->toHaveCount(1)
        ->and($up[0]['due_at'])->toBe('2026-11-24T06:50:00Z')
        ->and($up[0]['occurrence_start'])->toBe('2026-11-24T07:00:00Z');

    $item = ['event_id' => $e->id, 'occurrence_start' => '2026-11-24T07:00:00Z', 'offset_minutes' => 10];
    $this->postJson(DCAL_REM.'/reminders/claim', $item)->assertOk()->assertJson(['claimed' => false, 'reason' => 'early', 'server_now' => '2026-11-24T05:00:00.000Z']);

    dcalAt('2026-11-24T06:50:05Z');
    $this->postJson(DCAL_REM.'/reminders/claim', $item)->assertOk()->assertJson(['claimed' => true]);
    $this->postJson(DCAL_REM.'/reminders/claim', $item)->assertOk()->assertJson(['claimed' => false, 'reason' => 'taken']);
    $this->postJson(DCAL_REM.'/reminders/claim', ['event_id' => $e->id, 'occurrence_start' => '2030-01-01T00:00:00Z', 'offset_minutes' => 10])->assertJson(['reason' => 'unknown']);
    expect($this->getJson(DCAL_REM.'/reminders/upcoming')->json('reminders'))->toBe([]);
});

test('reminders that fell due while closed are listed once as missed, then dismissed', function () {
    dcalAt('2026-11-24T00:00:00Z');
    $a = dcalEvent(['start' => '2026-11-24T09:00', 'end' => '2026-11-24T09:30']);
    dcalEvent(['title' => 'Lunch', 'start' => '2026-11-24T12:00', 'end' => '2026-11-24T13:00']);

    dcalAt('2026-11-24T06:00:00Z');
    $missed = $this->getJson(DCAL_REM.'/reminders/missed')->assertOk()->json('reminders');
    expect(array_column($missed, 'title'))->toBe(['Review', 'Lunch']);

    $items = array_map(fn ($r) => array_intersect_key($r, array_flip(['event_id', 'occurrence_start', 'offset_minutes'])), $missed);
    $this->postJson(DCAL_REM.'/reminders/dismiss', ['items' => $items])->assertOk()->assertJson(['dismissed' => 2]);
    expect($this->getJson(DCAL_REM.'/reminders/missed')->json('reminders'))->toBe([]);
});

test('a moved event no longer reminds at its old time but does at the new one', function () {
    dcalAt('2026-11-24T05:00:00Z');
    $e = dcalEvent();

    $this->putJson(DCAL_REM."/events/{$e->id}", [
        'title' => 'Review', 'all_day' => false, 'tzid' => 'Asia/Jakarta',
        'start' => '2026-11-24T16:00', 'end' => '2026-11-24T17:00', 'reminders' => [10],
    ])->assertOk();

    dcalAt('2026-11-24T06:50:05Z');
    $old = ['event_id' => $e->id, 'occurrence_start' => '2026-11-24T07:00:00Z', 'offset_minutes' => 10];
    $this->postJson(DCAL_REM.'/reminders/claim', $old)->assertJson(['claimed' => false]);
    expect(array_column($this->getJson(DCAL_REM.'/reminders/upcoming?horizon=180')->json('reminders'), 'due_at'))->toBe(['2026-11-24T08:50:00Z']);
});

test('a reminder already past when the event was saved is never pending', function () {
    dcalAt('2026-11-24T06:55:00Z');
    dcalEvent();

    expect($this->getJson(DCAL_REM.'/reminders/missed')->json('reminders'))->toBe([])
        ->and($this->getJson(DCAL_REM.'/reminders/upcoming')->json('reminders'))->toBe([]);
});

test('all-day morning reminders fall at 09:00 in the event zone; deleted events never remind', function () {
    dcalAt('2026-11-23T00:00:00Z');
    $e = dcalEvent(['all_day' => true, 'start_date' => '2026-11-24', 'end_date' => '2026-11-24', 'reminders' => [-540]]);

    $up = $this->getJson(DCAL_REM.'/reminders/upcoming?horizon=2880')->json('reminders');
    expect($up[0]['due_at'])->toBe('2026-11-24T02:00:00Z');

    $this->deleteJson(DCAL_REM."/events/{$e->id}")->assertOk();
    expect($this->getJson(DCAL_REM.'/reminders/upcoming?horizon=2880')->json('reminders'))->toBe([]);
});

test('recurring occurrences remind separately', function () {
    dcalAt('2026-11-24T00:00:00Z');
    dcalEvent(['recurrence' => ['freq' => 'daily', 'count' => 3]]);

    expect(array_column($this->getJson(DCAL_REM.'/reminders/upcoming?horizon=2880')->json('reminders'), 'due_at'))
        ->toBe(['2026-11-24T06:50:00Z', '2026-11-25T06:50:00Z']);
});

test('review 2: a reminder already past when the event was last edited is not missed', function () {
    dcalAt('2026-11-24T00:00:00Z');
    $e = dcalEvent(['start' => '2026-11-24T09:00', 'end' => '2026-11-24T09:30']);

    dcalAt('2026-11-24T03:00:00Z');
    $e->update(['title' => 'Edited late']);

    dcalAt('2026-11-24T04:00:00Z');
    expect($this->getJson(DCAL_REM.'/reminders/missed')->json('reminders'))->toBe([]);
});
