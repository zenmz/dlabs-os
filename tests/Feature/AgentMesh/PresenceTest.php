<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Contracts\AvailabilitySource;
use App\AgentMesh\Contracts\FocusState;
use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Presence\PeerPresence;
use App\AgentMesh\Presence\PresenceService;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Schedule\ScheduleSources;
use App\Events\P2pInboundEvent;
use App\Models\Setting;
use App\Models\WorkspaceTask;
use App\Services\P2pService;
use Carbon\CarbonImmutable;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_PRS_SELF = 'a9000000000000000000000000000000000000000000000000000000000000a9';
const AGENT_MESH_PRS_PEER = 'b9000000000000000000000000000000000000000000000000000000000000b9';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_PRS_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);
    app(P2pService::class)->setPresenceState('unlocked');
});

function agentMeshPrsBlock(?array $block): void
{
    app()->instance(AvailabilitySource::class, new class($block) implements AvailabilitySource
    {
        public function __construct(private ?array $block) {}

        public function currentBlock(): ?array
        {
            return $this->block;
        }
    });
}

it('answers core.presence on a node without packages, through the core card', function () {
    $card = app(AgentRegistry::class)->cards()['core'];
    expect($card->announced())->toBe(['agent' => 'core', 'capabilities' => [['id' => 'core.presence', 'mode' => 'read', 'model' => false]]]);

    $result = app(AgentRegistry::class)->invoke('core.presence', [], Caller::owner());
    expect($result->status)->toBe('answered')->and($result->result['data'])->toBe(['presence' => 'online']);
});

it('is away when the screen is locked, even over a manual status', function () {
    app(PresenceService::class)->setManual('busy', CarbonImmutable::now()->addHour());
    app(P2pService::class)->setPresenceState('locked');

    expect(app(PresenceService::class)->current())->toBe('away');
});

it('takes a manual status over the calendar until it expires, then the calendar block', function () {
    agentMeshPrsBlock(['state' => 'busy', 'until' => now()->addHours(2)->toIso8601String()]);
    $presence = app(PresenceService::class);
    $presence->setManual('focus', CarbonImmutable::now()->addMinutes(30));
    expect($presence->current())->toBe('focus');

    $this->travel(31)->minutes();
    app(P2pService::class)->setPresenceState('unlocked');
    expect($presence->current())->toBe('busy');
});

it('keeps a manual status across restarts because core stores it', function () {
    app(PresenceService::class)->setManual('busy', CarbonImmutable::now()->addHour());
    app()->forgetInstance(PresenceService::class);

    expect(app(PresenceService::class)->current())->toBe('busy');
});

it('works without a calendar binding and when the calendar throws', function () {
    expect(app(PresenceService::class)->current())->toBe('online');
    app()->instance(AvailabilitySource::class, new class implements AvailabilitySource
    {
        public function currentBlock(): ?array
        {
            throw new RuntimeException('calendar down');
        }
    });
    expect(app(PresenceService::class)->current())->toBe('online');
});

it('reports focus from a manual focus or a focus block to the policy', function () {
    agentMeshPrsBlock(['state' => 'focus', 'until' => null]);

    expect(app(FocusState::class)->inFocus())->toBeTrue();
});

it('lets the owner set and clear the manual status through the API', function () {
    $this->putJson('/api/agent-mesh/presence', ['status' => 'away', 'until' => now()->addHour()->toIso8601String()])
        ->assertOk()->assertJsonPath('presence', 'away');
    $this->putJson('/api/agent-mesh/presence', ['status' => 'sleeping'])->assertStatus(422);
    $this->putJson('/api/agent-mesh/presence', ['status' => null])->assertOk()->assertJsonPath('manual', null);
});

it('shows a peer offline after 15 seconds without an answer, and its state once answered', function () {
    $project = new ProjectRef('tracker', 'p', AGENT_MESH_PRS_PEER);
    app(ProjectRoster::class)->receive(AGENT_MESH_PRS_PEER, [
        'project_ref' => $project->toArray(), 'version' => 1, 'title' => 'P', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_PRS_SELF]],
    ]);
    event(new P2pInboundEvent(['type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.card', 'id' => 'c', 'sender' => AGENT_MESH_PRS_PEER,
        'payload' => json_encode(['agent' => 'core', 'capabilities' => [['id' => 'core.presence', 'mode' => 'read', 'model' => false]]])]));
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_PRS_PEER, 'core.presence', $project, 'presence?');
    $view = app(PeerPresence::class);
    expect($view->of($ask->corrId))->toBe(['presence' => 'pending', 'status' => 'pending']);

    $this->travel(16)->seconds();
    expect($view->of($ask->corrId)['presence'])->toBe('offline');

    event(new P2pInboundEvent(['type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.answer', 'id' => 'a', 'sender' => AGENT_MESH_PRS_PEER,
        'payload' => json_encode(['corr_id' => $ask->corrId, 'status' => 'answered', 'text' => 'busy', 'data' => ['presence' => 'busy']])]));
    expect($view->of($ask->corrId))->toBe(['presence' => 'busy', 'status' => 'answered'])
        ->and(AgentOutbound::find($ask->corrId)->result['data']['presence'])->toBe('busy');
});

it('reads each schedule source on its own, keeps valid items only, and marks a failing source unavailable', function () {
    $sources = app(ScheduleSources::class);
    $sources->register('tracker.due', 'Due dates', fn () => [
        ['ref' => 't-1', 'title' => 'Ship', 'all_day' => true, 'due_date' => '2026-11-30', 'open_intent' => ['slug' => 'tracker', 'args' => ['task' => 1]]],
        ['ref' => 't-2', 'title' => 'Bad'],
    ]);
    $sources->register('code.broken', 'Broken', fn () => throw new RuntimeException('down'));

    // installed packages add their own sources; this test checks its own, in the listed order
    $ids = array_column($sources->list(), 'id');
    expect(array_values(array_intersect($ids, ['code.broken', 'core.tasks', 'tracker.due'])))->toBe(['code.broken', 'core.tasks', 'tracker.due'])
        ->and($ids)->toBe(array_values(array_unique($ids)))
        ->and($sources->itemsFrom('tracker.due', '2026-11-01', '2026-12-01')['items'])->toHaveCount(1)
        ->and($sources->itemsFrom('code.broken', '2026-11-01', '2026-12-01')['status'])->toBe('unavailable')
        ->and($sources->itemsFrom('missing.x', 'a', 'b')['status'])->toBe('unavailable');
    $this->getJson('/api/agent-mesh/schedule/sources/tracker.due?from=2026-11-01&to=2026-12-01')->assertOk()
        ->assertJsonPath('items.0.open_intent.slug', 'tracker');
});

it('never lets schedule items change the current calendar block', function () {
    app(ScheduleSources::class)->register('tracker.due', 'Due', fn () => [
        ['ref' => 't-1', 'title' => 'Now', 'all_day' => false, 'starts_at' => now()->toIso8601String(), 'open_intent' => []],
    ]);

    expect(app(PresenceService::class)->calendarBlock())->toBeNull()
        ->and(app(PresenceService::class)->current())->toBe('online');
});

it('keeps a manual focus for the policy while the screen is locked', function () {
    app(PresenceService::class)->setManual('focus', CarbonImmutable::now()->addHour());
    app(P2pService::class)->setPresenceState('locked');

    expect(app(PresenceService::class)->current())->toBe('away')
        ->and(app(FocusState::class)->inFocus())->toBeTrue();
});

it('treats a corrupt until as expired', function () {
    Setting::updateOrCreate(['key' => 'agent_mesh_manual_status'], ['value' => ['status' => 'busy', 'until' => 'not a time']]);

    expect(app(PresenceService::class)->manual())->toBeNull()
        ->and(app(PresenceService::class)->current())->toBe('online');
});

it('reports unknown for an answer without a valid presence state', function () {
    $project = new ProjectRef('tracker', 'p', AGENT_MESH_PRS_PEER);
    AgentOutbound::create(['corr_id' => 'corr-bad-presence', 'recipient' => AGENT_MESH_PRS_PEER, 'kind' => 'ask', 'capability' => 'core.presence',
        'project_key' => $project->key(), 'status' => 'answered', 'result' => ['text' => 'x', 'data' => ['presence' => 'sleeping']], 'answered_at' => now()]);

    expect(app(PeerPresence::class)->of('corr-bad-presence'))->toBe(['presence' => 'unknown', 'status' => 'answered']);
});

it('drops schedule items with non ISO-8601 dates or an oversized open_intent', function () {
    app(ScheduleSources::class)->register('tracker.due', 'Due', fn () => [
        ['ref' => 'a', 'title' => 'A', 'all_day' => true, 'due_date' => 'tomorrow', 'open_intent' => []],
        ['ref' => 'b', 'title' => 'B', 'all_day' => false, 'starts_at' => '2026-11-30T09:00:00+07:00', 'ends_at' => 'later', 'open_intent' => []],
        ['ref' => 'c', 'title' => 'C', 'all_day' => true, 'due_date' => '2026-11-30', 'open_intent' => ['blob' => str_repeat('x', 3000)]],
        ['ref' => 'd', 'title' => 'D', 'all_day' => false, 'starts_at' => '2026-11-30T09:00:00Z', 'ends_at' => '2026-11-30T10:00:00Z', 'open_intent' => ['slug' => 'x']],
    ]);

    expect(array_column(app(ScheduleSources::class)->itemsFrom('tracker.due', '2026-11-01', '2026-12-01')['items'], 'ref'))->toBe(['d']);
});

it('publishes core task due dates as the core.tasks source without touching availability', function () {
    WorkspaceTask::create(['title' => 'Ship release', 'status' => 'todo', 'priority' => 'high', 'due_date' => '2026-11-25']);
    WorkspaceTask::create(['title' => 'No date', 'status' => 'todo', 'priority' => 'low']);

    $items = app(ScheduleSources::class)->itemsFrom('core.tasks', '2026-11-01T00:00:00Z', '2026-11-30T00:00:00Z')['items'];
    expect($items)->toHaveCount(1)
        ->and($items[0])->toMatchArray(['title' => 'Ship release', 'all_day' => true, 'due_date' => '2026-11-25', 'status' => 'todo'])
        ->and($items[0]['open_intent'])->toBe(['slug' => 'core.tasks', 'args' => ['task' => WorkspaceTask::first()->id]])
        ->and(app(PresenceService::class)->calendarBlock())->toBeNull();
});
