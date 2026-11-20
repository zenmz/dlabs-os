<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Contracts\AvailabilitySource;
use App\AgentMesh\Presence\PresenceService;
use App\Models\Setting;
use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Support\CurrentBlock;
use Carbon\Carbon;
use Carbon\CarbonImmutable;

function dcalBlockEvent(string $start, string $end, string $showAs, array $over = []): Event
{
    return Event::create(array_replace([
        'title' => 'Secret '.$showAs, 'all_day' => false, 'tzid' => 'UTC', 'show_as' => $showAs,
        'starts_at' => CarbonImmutable::parse($start), 'ends_at' => CarbonImmutable::parse($end),
    ], $over));
}

function dcalBlockAt(string $iso): ?array
{
    return app(CurrentBlock::class)->at(CarbonImmutable::parse($iso));
}

afterEach(function () {
    CarbonImmutable::setTestNow();
    Carbon::setTestNow();
});

test('DCalendar binds the core AvailabilitySource contract', function () {
    expect(app(AvailabilitySource::class))->toBeInstanceOf(CurrentBlock::class);
});

test('a running busy event gives busy until its end, without any title', function () {
    dcalBlockEvent('2026-11-24T10:00:00Z', '2026-11-24T11:00:00Z', 'busy');

    $block = dcalBlockAt('2026-11-24T10:15:00Z');
    expect($block)->toBe(['state' => 'busy', 'until' => '2026-11-24T11:00:00+00:00'])
        ->and(json_encode($block))->not->toContain('Secret');
});

test('focus wins over an overlapping busy event, then busy resumes', function () {
    dcalBlockEvent('2026-11-24T10:00:00Z', '2026-11-24T11:00:00Z', 'focus');
    dcalBlockEvent('2026-11-24T10:30:00Z', '2026-11-24T12:00:00Z', 'busy');

    expect(dcalBlockAt('2026-11-24T10:45:00Z'))->toBe(['state' => 'focus', 'until' => '2026-11-24T11:00:00+00:00'])
        ->and(dcalBlockAt('2026-11-24T11:15:00Z'))->toBe(['state' => 'busy', 'until' => '2026-11-24T12:00:00+00:00']);
});

test('back-to-back busy events merge into one block', function () {
    dcalBlockEvent('2026-11-24T10:00:00Z', '2026-11-24T11:00:00Z', 'busy');
    dcalBlockEvent('2026-11-24T11:00:00Z', '2026-11-24T12:30:00Z', 'busy');

    expect(dcalBlockAt('2026-11-24T10:30:00Z')['until'])->toBe('2026-11-24T12:30:00+00:00');
});

test('nothing running, or only free events, gives null', function () {
    dcalBlockEvent('2026-11-24T10:00:00Z', '2026-11-24T11:00:00Z', 'free');

    expect(dcalBlockAt('2026-11-24T10:30:00Z'))->toBeNull()
        ->and(dcalBlockAt('2026-11-24T13:00:00Z'))->toBeNull();
});

test('a recurring focus occurrence counts at its own time', function () {
    dcalBlockEvent('2026-11-23T09:00:00Z', '2026-11-23T10:00:00Z', 'focus', ['rrule' => 'FREQ=DAILY']);

    expect(dcalBlockAt('2026-11-25T09:30:00Z'))->toBe(['state' => 'focus', 'until' => '2026-11-25T10:00:00+00:00']);
});

test('core presence: lock beats manual beats the calendar block beats online', function () {
    CarbonImmutable::setTestNow(CarbonImmutable::parse('2026-11-24T10:15:00Z'));
    Carbon::setTestNow(Carbon::parse('2026-11-24T10:15:00Z'));
    Setting::updateOrCreate(['key' => 'desktop_presence'], ['value' => ['state' => 'unlocked', 'at' => now()->timestamp]]);
    $presence = app(PresenceService::class);

    expect($presence->current())->toBe('online');

    dcalBlockEvent('2026-11-24T10:00:00Z', '2026-11-24T11:00:00Z', 'busy');
    expect($presence->current())->toBe('busy');

    $presence->setManual('online', CarbonImmutable::parse('2026-11-24T11:00:00Z'));
    expect($presence->current())->toBe('online');

    Setting::updateOrCreate(['key' => 'desktop_presence'], ['value' => ['state' => 'locked', 'at' => now()->timestamp]]);
    expect($presence->current())->toBe('away');
});

test('a failing calendar never breaks core presence', function () {
    Setting::updateOrCreate(['key' => 'desktop_presence'], ['value' => ['state' => 'unlocked', 'at' => now()->timestamp]]);
    Event::create(['title' => 'Bad', 'all_day' => false, 'tzid' => 'UTC', 'rrule' => 'FREQ=WEEKLY;BYDAY=1MO', 'starts_at' => now()->subHour(), 'ends_at' => now()->addHour()]);

    expect(app(PresenceService::class)->current())->toBe('online');
});

test('presence API reflects the calendar and accepts a manual status with expiry', function () {
    // core registers the agent-mesh provider only when the mesh is switched on; the API needs it
    app()->register(AgentMeshServiceProvider::class);
    Setting::updateOrCreate(['key' => 'desktop_presence'], ['value' => ['state' => 'unlocked', 'at' => now()->timestamp]]);
    dcalBlockEvent(now()->subMinutes(10)->toIso8601String(), now()->addMinutes(50)->toIso8601String(), 'focus');

    $this->getJson('/api/agent-mesh/presence')->assertOk()->assertJsonPath('presence', 'focus')->assertJsonPath('calendar.state', 'focus');

    $until = now()->addMinutes(30)->toIso8601String();
    $this->putJson('/api/agent-mesh/presence', ['status' => 'busy', 'until' => $until])->assertOk()->assertJsonPath('presence', 'busy');
    $this->putJson('/api/agent-mesh/presence', ['status' => null])->assertOk()->assertJsonPath('presence', 'focus');
});
