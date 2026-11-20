<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Policy\PolicyGates;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\Presence\PresenceService;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\Events\P2pInboundEvent;
use App\Models\Setting;
use App\Models\WorkspaceTask;
use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Models\Proposal;
use App\Services\P2pService;
use Carbon\Carbon;
use Carbon\CarbonImmutable;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Http;

const DCAL_SELF = 'c1000000000000000000000000000000000000000000000000000000000000c1';
const DCAL_PEER = 'd2000000000000000000000000000000000000000000000000000000000000d2';
const DCAL_STRANGER_CONTACT = 'e3000000000000000000000000000000000000000000000000000000000000e3';

function dcalProject(): ProjectRef
{
    return new ProjectRef('tracker', 'p-1', DCAL_SELF);
}

function dcalSend(string $sender, string $type, array $payload): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => $type, 'sender' => $sender,
        'id' => 'm-'.bin2hex(random_bytes(4)), 'payload' => json_encode($payload),
    ]));
}

function dcalAsk(string $sender, array $args = [], string $corr = 'corr-av-1'): void
{
    dcalSend($sender, 'agent.ask', ['corr_id' => $corr, 'capability' => 'dcalendar.availability', 'project_ref' => dcalProject()->toArray(), 'question' => 'free?', 'args' => (object) $args]);
}

/** @return list<array> payloads sent to `$to` of `$type` */
function dcalSent(string $to, string $type): array
{
    return Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['recipient'] === $to && $r['type'] === $type)
        ->map(fn ($pair) => json_decode($pair[0]['payload'], true))->values()->all();
}

function dcalEventAt(string $title, string $start, string $end, array $over = []): Event
{
    return Event::create(array_replace([
        'title' => $title, 'all_day' => false, 'tzid' => 'UTC', 'show_as' => 'busy',
        'starts_at' => CarbonImmutable::parse($start), 'ends_at' => CarbonImmutable::parse($end),
    ], $over));
}

beforeEach(function () {
    CarbonImmutable::setTestNow(CarbonImmutable::parse('2026-11-24T08:00:00Z'));
    Carbon::setTestNow(Carbon::parse('2026-11-24T08:00:00Z'));
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => DCAL_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [['endpoint_id' => DCAL_PEER], ['endpoint_id' => DCAL_STRANGER_CONTACT]]]),
    ]);
    app(ProjectRoster::class)->receive(DCAL_SELF, [
        'project_ref' => dcalProject()->toArray(), 'version' => 1, 'title' => 'P',
        'repo_hint' => null, 'members' => [['endpoint_id' => DCAL_PEER]],
    ]);
    Setting::updateOrCreate(['key' => 'desktop_presence'], ['value' => ['state' => 'unlocked', 'at' => now()->timestamp]]);
    Setting::updateOrCreate(['key' => 'dcalendar.preferences'], ['value' => ['timezone' => 'UTC']]);
});

afterEach(function () {
    CarbonImmutable::setTestNow();
    Carbon::setTestNow();
});

test('the dcalendar card is registered with a model-free availability and an action proposal', function () {
    $card = collect(app(AgentRegistry::class)->cards())->firstWhere('agent', 'dcalendar');

    expect($card->announced()['capabilities'])->toBe([
        ['id' => 'dcalendar.availability', 'mode' => 'read', 'model' => false],
        ['id' => 'dcalendar.propose_slot', 'mode' => 'action', 'model' => false],
    ])->and(app(PolicyGates::class)->isFocusExempt('dcalendar.availability'))->toBeTrue();
});

test('a member gets untitled merged blocks as data plus a short text', function () {
    dcalEventAt('Secret one', '2026-11-25T10:00:00Z', '2026-11-25T11:00:00Z');
    dcalEventAt('Secret two', '2026-11-25T11:00:00Z', '2026-11-25T12:00:00Z', ['location' => 'Room 9']);

    dcalAsk(DCAL_PEER, ['from' => '2026-11-25T00:00:00Z', 'to' => '2026-11-26T00:00:00Z']);

    $answer = dcalSent(DCAL_PEER, 'agent.answer')[0];
    expect($answer['status'])->toBe('answered')
        ->and($answer['text'])->toContain('1 busy')
        ->and(collect($answer['data']['blocks'])->firstWhere('kind', 'busy'))->toBe(['start' => '2026-11-25T10:00:00Z', 'end' => '2026-11-25T12:00:00Z', 'kind' => 'busy'])
        ->and($answer['data']['shared'])->toBe([])
        ->and(json_encode($answer))->not->toContain('Secret')->not->toContain('Room 9');
});

test('a contact outside the project is denied not_member', function () {
    dcalEventAt('Secret', '2026-11-25T10:00:00Z', '2026-11-25T11:00:00Z');

    dcalAsk(DCAL_STRANGER_CONTACT);

    $answer = dcalSent(DCAL_STRANGER_CONTACT, 'agent.answer')[0];
    expect($answer['status'])->toBe('denied')->and($answer['reason'])->toBe('not_member')->and($answer['data'] ?? null)->toBeNull();
});

test('while the project is private the answer is denied private', function () {
    app(PrivateProjects::class)->set(dcalProject(), true);

    dcalAsk(DCAL_PEER);

    expect(dcalSent(DCAL_PEER, 'agent.answer')[0])->toMatchArray(['status' => 'denied', 'reason' => 'private']);
});

test('in focus the answer still comes, with the focus span as a focus block', function () {
    app(PresenceService::class)->setManual('focus', CarbonImmutable::parse('2026-11-24T10:00:00Z'));
    dcalEventAt('Secret', '2026-11-25T10:00:00Z', '2026-11-25T11:00:00Z');

    dcalAsk(DCAL_PEER, ['from' => '2026-11-24T08:00:00Z', 'to' => '2026-11-26T00:00:00Z']);

    $data = dcalSent(DCAL_PEER, 'agent.answer')[0]['data'];
    expect($data['presence'])->toBe('focus')
        ->and(collect($data['blocks'])->firstWhere('kind', 'focus'))->toBe(['start' => '2026-11-24T08:00:00Z', 'end' => '2026-11-24T10:00:00Z', 'kind' => 'focus'])
        ->and(collect($data['blocks'])->where('kind', 'busy')->count())->toBe(1);
});

test('titles appear only for events shared to the asking project', function () {
    $p = dcalProject();
    dcalEventAt('Sprint review', '2026-11-25T14:00:00Z', '2026-11-25T15:00:00Z', ['visibility' => 'shared', 'project_provider' => $p->provider, 'project_uid' => $p->uid, 'project_creator' => $p->creator]);
    dcalEventAt('Other project', '2026-11-25T16:00:00Z', '2026-11-25T17:00:00Z', ['visibility' => 'shared', 'project_provider' => 'tracker', 'project_uid' => 'other', 'project_creator' => DCAL_SELF]);

    dcalAsk(DCAL_PEER, ['from' => '2026-11-25T00:00:00Z', 'to' => '2026-11-26T00:00:00Z']);

    $data = dcalSent(DCAL_PEER, 'agent.answer')[0]['data'];
    expect($data['shared'])->toBe([['start' => '2026-11-25T14:00:00Z', 'end' => '2026-11-25T15:00:00Z', 'title' => 'Sprint review']])
        ->and(json_encode($data))->not->toContain('Other project');
});

test('the range is clipped to now..31 days and schedule items never appear', function () {
    WorkspaceTask::create(['title' => 'Task due', 'status' => 'todo', 'due_date' => '2026-11-25']);

    dcalAsk(DCAL_PEER, ['from' => '2026-10-01T00:00:00Z', 'to' => '2027-03-01T00:00:00Z']);

    $data = dcalSent(DCAL_PEER, 'agent.answer')[0]['data'];
    expect($data['range'])->toBe(['from' => '2026-11-24T08:00:00Z', 'to' => '2026-12-25T08:00:00Z'])
        ->and(collect($data['blocks'])->whereIn('kind', ['busy', 'focus'])->count())->toBe(0)
        ->and(json_encode($data))->not->toContain('Task due');
});

test('working hours in the owner zone turn the rest of the day into outside_hours', function () {
    Setting::updateOrCreate(['key' => 'dcalendar.preferences'], ['value' => ['timezone' => 'Asia/Jakarta']]);

    dcalAsk(DCAL_PEER, ['from' => '2026-11-25T00:00:00Z', 'to' => '2026-11-26T00:00:00Z']);

    $outside = collect(dcalSent(DCAL_PEER, 'agent.answer')[0]['data']['blocks'])->where('kind', 'outside_hours')->values();
    // Jakarta 09:00-17:00 is 02:00-10:00 UTC
    expect($outside->first())->toBe(['start' => '2026-11-25T00:00:00Z', 'end' => '2026-11-25T02:00:00Z', 'kind' => 'outside_hours'])
        ->and($outside->get(1))->toBe(['start' => '2026-11-25T10:00:00Z', 'end' => '2026-11-26T00:00:00Z', 'kind' => 'outside_hours']);
});

test('a meeting proposal waits for approval, then for the owner to pick a slot', function () {
    dcalEventAt('Busy', '2026-11-26T09:00:00Z', '2026-11-26T10:00:00Z');
    dcalSend(DCAL_PEER, 'agent.action_request', ['corr_id' => 'corr-prop-1', 'capability' => 'dcalendar.propose_slot', 'project_ref' => dcalProject()->toArray(), 'args' => [
        'title' => 'Review module X', 'duration_minutes' => 30,
        'candidates' => [['start' => '2026-11-26T09:00:00Z', 'end' => '2026-11-26T09:30:00Z'], ['start' => '2026-11-26T13:00:00Z', 'end' => '2026-11-26T13:30:00Z']],
    ]]);
    expect(dcalSent(DCAL_PEER, 'agent.action_result'))->toBe([])->and(Proposal::count())->toBe(0);

    expect(app(ApprovalQueue::class)->approve(DCAL_PEER, 'corr-prop-1'))->toBe(['status' => 'running']);
    $list = $this->getJson('/api/plugins/dcalendar/proposals')->assertOk()->json('proposals');
    expect($list)->toHaveCount(1)
        ->and(array_column($list[0]['candidates'], 'conflict'))->toBe([true, false])
        ->and($list[0]['can_share'])->toBeTrue();

    $this->postJson("/api/plugins/dcalendar/proposals/{$list[0]['id']}/accept", ['index' => 1, 'share' => true])->assertOk();

    $event = Event::where('title', 'Review module X')->sole();
    expect($event->visibility)->toBe('shared')->and($event->starts_at->toIso8601String())->toBe('2026-11-26T13:00:00+00:00');
    $result = dcalSent(DCAL_PEER, 'agent.action_result')[0];
    expect($result['status'])->toBe('done')->and($result['artifacts'])->toBe(['start' => '2026-11-26T13:00:00Z', 'end' => '2026-11-26T13:30:00Z'])
        ->and(json_encode($result))->not->toContain('Busy');

    $this->postJson("/api/plugins/dcalendar/proposals/{$list[0]['id']}/accept", ['index' => 0])->assertUnprocessable();
});

test('declining a proposal answers rejected owner_rejected and creates nothing', function () {
    dcalSend(DCAL_PEER, 'agent.action_request', ['corr_id' => 'corr-prop-2', 'capability' => 'dcalendar.propose_slot', 'project_ref' => dcalProject()->toArray(), 'args' => [
        'title' => 'Sync', 'duration_minutes' => 30, 'candidates' => [['start' => '2026-11-26T13:00:00Z', 'end' => '2026-11-26T13:30:00Z']],
    ]]);
    app(ApprovalQueue::class)->approve(DCAL_PEER, 'corr-prop-2');

    $this->postJson('/api/plugins/dcalendar/proposals/'.Proposal::sole()->id.'/reject')->assertOk();

    expect(dcalSent(DCAL_PEER, 'agent.action_result')[0])->toMatchArray(['status' => 'rejected', 'reason' => 'owner_rejected'])
        ->and(Event::where('title', 'Sync')->exists())->toBeFalse();
});

test('a proposal that core already timed out cannot be accepted and leaves no event', function () {
    dcalSend(DCAL_PEER, 'agent.action_request', ['corr_id' => 'corr-prop-3', 'capability' => 'dcalendar.propose_slot', 'project_ref' => dcalProject()->toArray(), 'args' => [
        'title' => 'Late', 'duration_minutes' => 30, 'candidates' => [['start' => '2026-11-26T13:00:00Z', 'end' => '2026-11-26T13:30:00Z']],
    ]]);
    app(ApprovalQueue::class)->approve(DCAL_PEER, 'corr-prop-3');
    config(['agent_mesh.async_max_minutes' => 30]);
    $this->travel(31)->minutes();
    app(AgentMeshSweeper::class)->tick();

    $this->postJson('/api/plugins/dcalendar/proposals/'.Proposal::sole()->id.'/accept', ['index' => 0])->assertUnprocessable();
    expect(Proposal::sole()->status)->toBe('expired')->and(Event::where('title', 'Late')->exists())->toBeFalse();
});
