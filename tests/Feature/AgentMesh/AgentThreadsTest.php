<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Models\AgentThread;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Threads\AgentThreads;
use App\AgentMesh\Threads\SessionKey;
use App\AgentMesh\Threads\ThreadMaterials;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_THR_SELF = 'a5000000000000000000000000000000000000000000000000000000000000a5';
const AGENT_MESH_THR_OPENER = 'b5000000000000000000000000000000000000000000000000000000000000b5';
const AGENT_MESH_THR_OTHER = 'c5000000000000000000000000000000000000000000000000000000000000c5';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    app()->offsetUnset(IsolatedAnswerer::class);
    app()->offsetUnset(ContactBudget::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_THR_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [
            ['endpoint_id' => AGENT_MESH_THR_OPENER], ['endpoint_id' => AGENT_MESH_THR_OTHER],
        ]]),
    ]);
    agentMeshThrRoster(1, [AGENT_MESH_THR_SELF, AGENT_MESH_THR_OPENER, AGENT_MESH_THR_OTHER]);
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.activity', 'read', false, 'x', [], fn () => ['text' => 'busy with X']),
        new Capability('tracker.summary', 'read', true, 'x', [], fn () => ['text' => 'summary']),
        new Capability('tracker.plant', 'action', false, 'x', [], fn () => 'planted'),
    ]));
});

function agentMeshThrProject(): ProjectRef
{
    return new ProjectRef('tracker', 'p-1', AGENT_MESH_THR_OPENER);
}

function agentMeshThrRow(string $threadId): ?AgentThread
{
    return AgentThread::query()->where('thread_id', $threadId)->first();
}

function agentMeshThrRoster(int $version, array $ids): void
{
    app(ProjectRoster::class)->receive(AGENT_MESH_THR_OPENER, [
        'project_ref' => agentMeshThrProject()->toArray(), 'version' => $version, 'title' => 'P', 'repo_hint' => null,
        'members' => array_map(fn ($id) => ['endpoint_id' => $id], $ids),
    ]);
}

function agentMeshThrFrame(string $sender, string $type, array $payload): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => $type, 'sender' => $sender,
        'id' => 'm-'.bin2hex(random_bytes(6)), 'payload' => json_encode($payload),
    ]));
}

function agentMeshThrOpen(string $threadId = 'thread-0001', int $maxTurns = 6, int $maxWall = 600, string $opener = AGENT_MESH_THR_OPENER): void
{
    agentMeshThrFrame($opener, 'agent.thread_open', [
        'thread_id' => $threadId, 'project_ref' => agentMeshThrProject()->toArray(),
        'participants' => ['tracker@'.AGENT_MESH_THR_SELF], 'topic' => 'Estimate',
        'caps' => ['max_turns' => $maxTurns, 'max_wall_s' => $maxWall],
    ]);
}

function agentMeshThrAsk(int $turn, string $threadId = 'thread-0001', string $sender = AGENT_MESH_THR_OPENER, string $capability = 'tracker.activity'): void
{
    agentMeshThrFrame($sender, 'agent.ask', [
        'corr_id' => "corr-{$threadId}-{$turn}-".substr($sender, 0, 4), 'thread_id' => $threadId, 'turn' => $turn,
        'capability' => $capability, 'project_ref' => agentMeshThrProject()->toArray(), 'question' => 'and then?', 'args' => (object) [],
    ]);
}

function agentMeshThrSent(string $type, Closure $match): bool
{
    return Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === $type
        && $match(json_decode($r['payload'], true), $r['recipient']))->isNotEmpty();
}

it('answers turns only from senders listed for a thread it received an open for', function () {
    agentMeshThrOpen();
    agentMeshThrAsk(1, sender: AGENT_MESH_THR_OTHER);

    expect(AgentInbound::count())->toBe(0)
        ->and(AgentAuditEntry::where('summary', 'not_participant')->where('decision', 'denied')->count())->toBe(1);
});

it('treats a thread_id it never saw opened as no thread', function () {
    agentMeshThrAsk(1, 'thread-unknown');

    expect(AgentInbound::first()->thread_id)->toBeNull()
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'answered'))->toBeTrue();
});

it('keys sessions per thread and per capability so state never crosses', function () {
    $project = agentMeshThrProject();
    $a = SessionKey::for(Caller::peer(AGENT_MESH_THR_OPENER, $project, 'thread-a'), 'tracker.summary');
    $b = SessionKey::for(Caller::peer(AGENT_MESH_THR_OPENER, $project, 'thread-b'), 'tracker.summary');
    $c = SessionKey::for(Caller::peer(AGENT_MESH_THR_OPENER, $project), 'tracker.summary');
    $d = SessionKey::for(Caller::peer(AGENT_MESH_THR_OPENER, new ProjectRef('tracker', 'p-2', AGENT_MESH_THR_OPENER)), 'tracker.summary');

    expect(array_unique([$a, $b, $c, $d]))->toHaveCount(4);
});

it('closes with max_turns after the last turn and answers later turns closed', function () {
    agentMeshThrOpen(maxTurns: 2);
    agentMeshThrAsk(1);
    agentMeshThrAsk(2);
    agentMeshThrAsk(3);

    expect(agentMeshThrRow('thread-0001')->close_reason)->toBe('max_turns')
        ->and(agentMeshThrSent('agent.thread_close', fn ($p, $to) => $p['reason'] === 'max_turns' && $to === AGENT_MESH_THR_OPENER))->toBeTrue()
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'closed' && $p['turn'] === 3))->toBeTrue();
});

it('starts the wall clock at the first turn and closes with max_wall', function () {
    agentMeshThrOpen(maxWall: 60);
    $this->travel(10)->minutes();
    agentMeshThrAsk(1);
    expect(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'answered'))->toBeTrue();

    $this->travel(2)->minutes();
    agentMeshThrAsk(2);
    expect(agentMeshThrRow('thread-0001')->close_reason)->toBe('max_wall');
});

it('closes with budget when the contact budget runs out mid-thread', function () {
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    agentMeshThrOpen();
    agentMeshThrAsk(1, capability: 'tracker.summary');
    app()->instance(ContactBudget::class, new class implements ContactBudget
    {
        public function exhausted(): bool
        {
            return true;
        }
    });
    agentMeshThrAsk(2, capability: 'tracker.summary');

    expect(agentMeshThrRow('thread-0001')->close_reason)->toBe('budget')
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'closed' && ($p['reason'] ?? null) === 'budget'))->toBeTrue();
});

it('sends stopped when the owner stops a thread and answers the next turn closed', function () {
    agentMeshThrOpen();
    expect(app(AgentThreads::class)->stop(agentMeshThrRow('thread-0001')->id))->toBeTrue()
        ->and(agentMeshThrSent('agent.thread_close', fn ($p) => $p['reason'] === 'stopped'))->toBeTrue();

    agentMeshThrAsk(1);
    expect(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'closed'))->toBeTrue();
});

it('evaluates policy per turn, so a member removed mid-thread is denied', function () {
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.thread_open', [
        'thread_id' => 'thread-0002', 'project_ref' => agentMeshThrProject()->toArray(),
        'participants' => ['tracker@'.AGENT_MESH_THR_SELF, 'tracker@'.AGENT_MESH_THR_OTHER], 'topic' => 'x',
        'caps' => ['max_turns' => 5, 'max_wall_s' => 600],
    ]);
    agentMeshThrAsk(1, 'thread-0002', AGENT_MESH_THR_OTHER);
    agentMeshThrRoster(2, [AGENT_MESH_THR_SELF, AGENT_MESH_THR_OPENER]);
    agentMeshThrAsk(2, 'thread-0002', AGENT_MESH_THR_OTHER);

    expect(agentMeshThrSent('agent.answer', fn ($p, $to) => $to === AGENT_MESH_THR_OTHER && $p['status'] === 'denied' && $p['reason'] === 'not_member'))->toBeTrue();
});

it('answers thread.ask on the opener node only from the thread materials, under no card', function () {
    $materials = app(ThreadMaterials::class);
    $materials->register('spec', fn (AgentThread $thread, string $q) => ['text' => "from {$thread->materials_ref}: {$q}"]);
    app(PeerCards::class);

    $opener = new ProjectRef('tracker', 'p-own', AGENT_MESH_THR_SELF);
    app(ProjectRoster::class)->publish($opener, 'Own', null, [['endpoint_id' => AGENT_MESH_THR_OTHER]]);
    $thread = app(AgentThreads::class)->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'Audit', ['max_turns' => 4, 'max_wall_s' => 600], 'spec:module-x');

    expect(agentMeshThrSent('agent.thread_open', fn ($p, $to) => $to === AGENT_MESH_THR_OTHER && $p['materials_ref'] === 'spec:module-x'))->toBeTrue();

    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.ask', [
        'corr_id' => 'corr-thread-ask', 'thread_id' => $thread->thread_id, 'turn' => 1, 'capability' => 'thread.ask',
        'project_ref' => $opener->toArray(), 'question' => 'which AC?', 'args' => (object) [],
    ]);

    expect(agentMeshThrSent('agent.answer', fn ($p, $to) => $to === AGENT_MESH_THR_OTHER && $p['status'] === 'answered'
        && $p['text'] === 'from spec:module-x: which AC?'))->toBeTrue()
        ->and(app(AgentRegistry::class)->capability('thread.ask'))->toBeNull();
});

it('answers thread.ask unavailable when the opener package registered no materials resolver', function () {
    $opener = new ProjectRef('tracker', 'p-own', AGENT_MESH_THR_SELF);
    app(ProjectRoster::class)->publish($opener, 'Own', null, [['endpoint_id' => AGENT_MESH_THR_OTHER]]);
    $thread = app(AgentThreads::class)->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'Audit', ['max_turns' => 4, 'max_wall_s' => 600], 'none:x');

    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.ask', [
        'corr_id' => 'corr-thread-ask', 'thread_id' => $thread->thread_id, 'turn' => 1, 'capability' => 'thread.ask',
        'project_ref' => $opener->toArray(), 'question' => 'q', 'args' => (object) [],
    ]);

    expect(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'unavailable'))->toBeTrue();
});

it('marks a thread waiting while its action awaits approval and live again after the decision', function () {
    agentMeshThrOpen();
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.action_request', [
        'corr_id' => 'corr-thread-act', 'thread_id' => 'thread-0001', 'capability' => 'tracker.plant',
        'project_ref' => agentMeshThrProject()->toArray(), 'args' => ['n' => 1],
    ]);
    expect(agentMeshThrRow('thread-0001')->state)->toBe('waiting')
        ->and(AgentInbound::where('corr_id', 'corr-thread-act')->value('state'))->toBe('pending_approval');

    app(ApprovalQueue::class)->approve(AGENT_MESH_THR_OPENER, 'corr-thread-act');
    expect(agentMeshThrRow('thread-0001')->state)->toBe('live');
});

it('does not count waiting time against max_wall', function () {
    agentMeshThrOpen(maxWall: 120);
    agentMeshThrAsk(1);
    app(AgentThreads::class)->setWaiting(agentMeshThrRow('thread-0001'), true);
    $this->travel(10)->minutes();
    app(AgentThreads::class)->setWaiting(agentMeshThrRow('thread-0001'), false);
    agentMeshThrAsk(2);

    expect(agentMeshThrRow('thread-0001')->state)->toBe('live');
});

it('closes a fourth live thread from one peer with rate, but not when one of them is waiting', function () {
    foreach (['thread-0001', 'thread-0002', 'thread-0003'] as $id) {
        agentMeshThrOpen($id);
    }
    app(AgentThreads::class)->setWaiting(agentMeshThrRow('thread-0001'), true);
    agentMeshThrOpen('thread-0004');
    expect(agentMeshThrRow('thread-0004')->state)->toBe('live');

    agentMeshThrOpen('thread-0005');
    expect(agentMeshThrRow('thread-0005')->close_reason)->toBe('rate')
        ->and(agentMeshThrSent('agent.thread_close', fn ($p) => $p['thread_id'] === 'thread-0005' && $p['reason'] === 'rate'))->toBeTrue();
});

it('logs every turn with its thread_id', function () {
    agentMeshThrOpen();
    agentMeshThrAsk(1);
    agentMeshThrAsk(2);

    expect(AgentAuditEntry::where('thread_id', 'thread-0001')->where('decision', 'allowed')->count())->toBe(2);
});

it('does not answer the same turn twice', function () {
    agentMeshThrOpen();
    agentMeshThrAsk(1);
    agentMeshThrAsk(1);

    expect(AgentInbound::count())->toBe(1)
        ->and(agentMeshThrRow('thread-0001')->turns)->toBe(1);
});

it('sends done when the opener finishes, and closes locally on a close from a listed participant', function () {
    $opener = new ProjectRef('tracker', 'p-own', AGENT_MESH_THR_SELF);
    app(ProjectRoster::class)->publish($opener, 'Own', null, [['endpoint_id' => AGENT_MESH_THR_OTHER]]);
    $threads = app(AgentThreads::class);
    $a = $threads->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'A', ['max_turns' => 4, 'max_wall_s' => 600]);
    $threads->close($a, 'done');
    expect(agentMeshThrSent('agent.thread_close', fn ($p) => $p['thread_id'] === $a->thread_id && $p['reason'] === 'done'))->toBeTrue();

    $b = $threads->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'B', ['max_turns' => 4, 'max_wall_s' => 600]);
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.thread_close', ['thread_id' => $b->thread_id, 'reason' => 'stopped']);
    expect($b->refresh()->state)->toBe('live');
    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.thread_close', ['thread_id' => $b->thread_id, 'reason' => 'stopped']);
    expect($b->refresh()->close_reason)->toBe('stopped');
});

it('records answered turns on the opener node for the monitor', function () {
    $opener = new ProjectRef('tracker', 'p-own', AGENT_MESH_THR_SELF);
    app(ProjectRoster::class)->publish($opener, 'Own', null, [['endpoint_id' => AGENT_MESH_THR_OTHER]]);
    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.card', ['agent' => 'code', 'capabilities' => [['id' => 'code.activity', 'mode' => 'read', 'model' => true]]]);
    $threads = app(AgentThreads::class);
    $thread = $threads->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'A', ['max_turns' => 4, 'max_wall_s' => 600]);
    $ask = $threads->ask($thread->thread_id, AGENT_MESH_THR_OTHER, 'code.activity', 'what?');

    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.answer', ['corr_id' => $ask->corrId, 'thread_id' => $thread->thread_id, 'turn' => 1, 'status' => 'answered', 'text' => 'commits']);

    $this->getJson('/api/agent-mesh/threads/'.$thread->id)->assertOk()
        ->assertJsonPath('turns.0.direction', 'out')
        ->assertJsonPath('turns.1.text', 'commits');
    $this->postJson('/api/agent-mesh/threads/'.$thread->id.'/stop')->assertOk();
    $this->postJson('/api/agent-mesh/threads/'.$thread->id.'/stop')->assertStatus(409);
});

it('drops a turn whose project_ref is not the thread project', function () {
    agentMeshThrOpen();
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.ask', [
        'corr_id' => 'corr-wrong-project', 'thread_id' => 'thread-0001', 'turn' => 1, 'capability' => 'tracker.activity',
        'project_ref' => (new ProjectRef('tracker', 'other', AGENT_MESH_THR_OPENER))->toArray(), 'question' => 'q', 'args' => (object) [],
    ]);

    expect(AgentInbound::count())->toBe(0)
        ->and(AgentAuditEntry::where('summary', 'wrong_project')->count())->toBe(1);
});

it('drops a turn number that does not increase', function () {
    agentMeshThrOpen();
    agentMeshThrAsk(2);
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.ask', [
        'corr_id' => 'corr-replayed-turn', 'thread_id' => 'thread-0001', 'turn' => 1, 'capability' => 'tracker.activity',
        'project_ref' => agentMeshThrProject()->toArray(), 'question' => 'q', 'args' => (object) [],
    ]);

    expect(AgentInbound::count())->toBe(1)
        ->and(AgentAuditEntry::where('summary', 'stale_turn')->count())->toBe(1);
});

it('holds a turn while the thread waits and answers it once every pending action is decided', function () {
    agentMeshThrOpen();
    foreach (['corr-act-a', 'corr-act-b'] as $corr) {
        agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.action_request', [
            'corr_id' => $corr, 'thread_id' => 'thread-0001', 'capability' => 'tracker.plant',
            'project_ref' => agentMeshThrProject()->toArray(), 'args' => ['n' => 1],
        ]);
    }
    agentMeshThrAsk(1);
    expect(AgentInbound::where('state', 'held')->count())->toBe(1)
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'answered'))->toBeFalse();

    app(ApprovalQueue::class)->reject(AGENT_MESH_THR_OPENER, 'corr-act-a');
    expect(agentMeshThrRow('thread-0001')->state)->toBe('waiting');

    app(ApprovalQueue::class)->approve(AGENT_MESH_THR_OPENER, 'corr-act-b');
    expect(agentMeshThrRow('thread-0001')->state)->toBe('live')
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'answered' && $p['turn'] === 1))->toBeTrue();
});

it('counts a waiting thread with a held turn toward the live limit', function () {
    foreach (['thread-0001', 'thread-0002', 'thread-0003'] as $id) {
        agentMeshThrOpen($id);
    }
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.action_request', [
        'corr_id' => 'corr-act-w', 'thread_id' => 'thread-0001', 'capability' => 'tracker.plant',
        'project_ref' => agentMeshThrProject()->toArray(), 'args' => [],
    ]);
    $this->travel(61)->seconds();
    agentMeshThrAsk(1);
    agentMeshThrOpen('thread-0004');

    expect(agentMeshThrRow('thread-0004')->close_reason)->toBe('rate');
});

it('limits thread_open per minute before storing anything', function () {
    foreach (range(1, 7) as $i) {
        agentMeshThrOpen(sprintf('thread-limit-%02d', $i));
    }

    expect(AgentThread::count())->toBeLessThan(7)
        ->and(AgentAuditEntry::where('kind', 'thread')->where('summary', 'rate')->count())->toBeGreaterThan(0);
});

it('runs private and budget checks for thread.ask before resolving', function () {
    app(ThreadMaterials::class)->register('spec', fn () => ['text' => 'secret materials']);
    app(ThreadMaterials::class)->register('free', fn () => ['text' => 'model-free'], model: false);
    $opener = new ProjectRef('tracker', 'p-own', AGENT_MESH_THR_SELF);
    app(ProjectRoster::class)->publish($opener, 'Own', null, [['endpoint_id' => AGENT_MESH_THR_OTHER]]);
    $threads = app(AgentThreads::class);
    $a = $threads->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'A', ['max_turns' => 4, 'max_wall_s' => 600], 'spec:x');
    $b = $threads->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'B', ['max_turns' => 4, 'max_wall_s' => 600], 'free:x');
    $ask = fn ($thread, $corr, $turn = 1) => agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.ask', [
        'corr_id' => $corr, 'thread_id' => $thread->thread_id, 'turn' => $turn, 'capability' => 'thread.ask',
        'project_ref' => $opener->toArray(), 'question' => 'q', 'args' => (object) [],
    ]);

    app(PrivateProjects::class)->set($opener, true);
    $ask($a, 'corr-ta-private');
    expect(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'denied' && $p['reason'] === 'private'))->toBeTrue();

    app(PrivateProjects::class)->set($opener, false);
    app()->instance(ContactBudget::class, new class implements ContactBudget
    {
        public function exhausted(): bool
        {
            return true;
        }
    });
    $this->travel(61)->seconds();
    $ask($b, 'corr-ta-free');
    $ask($a, 'corr-ta-budget', 2);
    expect(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'answered' && $p['text'] === 'model-free'))->toBeTrue()
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'closed' && ($p['reason'] ?? null) === 'budget'))->toBeTrue()
        ->and(agentMeshThrSent('agent.answer', fn ($p) => ($p['text'] ?? '') === 'secret materials'))->toBeFalse();
});

it('keeps threads with the same id from two openers apart', function () {
    agentMeshThrOpen('thread-shared');
    app(ProjectRoster::class)->receive(AGENT_MESH_THR_OTHER, [
        'project_ref' => (new ProjectRef('tracker', 'p-other', AGENT_MESH_THR_OTHER))->toArray(), 'version' => 1, 'title' => 'O',
        'repo_hint' => null, 'members' => [['endpoint_id' => AGENT_MESH_THR_SELF]],
    ]);
    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.thread_open', [
        'thread_id' => 'thread-shared', 'project_ref' => (new ProjectRef('tracker', 'p-other', AGENT_MESH_THR_OTHER))->toArray(),
        'participants' => ['tracker@'.AGENT_MESH_THR_SELF], 'topic' => 'x', 'caps' => ['max_turns' => 2, 'max_wall_s' => 600],
    ]);

    expect(AgentThread::where('thread_id', 'thread-shared')->count())->toBe(2);
});

function agentMeshThrWaiting(array $participants = []): void
{
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.thread_open', [
        'thread_id' => 'thread-0001', 'project_ref' => agentMeshThrProject()->toArray(),
        'participants' => array_merge(['tracker@'.AGENT_MESH_THR_SELF], $participants), 'topic' => 'x',
        'caps' => ['max_turns' => 6, 'max_wall_s' => 600],
    ]);
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.action_request', [
        'corr_id' => 'corr-wait-act', 'thread_id' => 'thread-0001', 'capability' => 'tracker.plant',
        'project_ref' => agentMeshThrProject()->toArray(), 'args' => [],
    ]);
}

it('answers held turns closed when their thread closes', function () {
    agentMeshThrWaiting();
    agentMeshThrAsk(1);
    expect(AgentInbound::where('state', 'held')->count())->toBe(1);

    app(AgentThreads::class)->stop(agentMeshThrRow('thread-0001')->id);

    expect(AgentInbound::where('state', 'held')->count())->toBe(0)
        ->and(agentMeshThrSent('agent.answer', fn ($p) => $p['status'] === 'closed' && $p['turn'] === 1))->toBeTrue();
});

it('holds at most one turn per sender and never holds a turn the policy refuses', function () {
    agentMeshThrWaiting(['tracker@'.AGENT_MESH_THR_OTHER]);
    agentMeshThrAsk(1);
    agentMeshThrAsk(2);
    agentMeshThrRoster(2, [AGENT_MESH_THR_SELF, AGENT_MESH_THR_OPENER]);
    agentMeshThrAsk(1, sender: AGENT_MESH_THR_OTHER);

    expect(AgentInbound::where('state', 'held')->count())->toBe(1)
        ->and(AgentAuditEntry::where('summary', 'held_limit')->count())->toBe(1)
        ->and(agentMeshThrSent('agent.answer', fn ($p, $to) => $to === AGENT_MESH_THR_OTHER && $p['reason'] === 'not_member'))->toBeTrue();
});

it('treats a thread question without a turn as malformed', function () {
    agentMeshThrOpen();
    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.ask', [
        'corr_id' => 'corr-no-turn', 'thread_id' => 'thread-0001', 'capability' => 'tracker.activity',
        'project_ref' => agentMeshThrProject()->toArray(), 'question' => 'q', 'args' => (object) [],
    ]);

    expect(AgentInbound::count())->toBe(0)
        ->and(AgentAuditEntry::where('summary', 'malformed')->count())->toBe(1);
});

it('releases one held turn per approval and leaves the rest to the sweeper', function () {
    agentMeshThrWaiting(['tracker@'.AGENT_MESH_THR_OTHER]);
    agentMeshThrAsk(1);
    agentMeshThrAsk(1, sender: AGENT_MESH_THR_OTHER);
    expect(AgentInbound::where('state', 'held')->count())->toBe(2);

    app(ApprovalQueue::class)->approve(AGENT_MESH_THR_OPENER, 'corr-wait-act');
    expect(AgentInbound::where('state', 'held')->count())->toBe(1);

    app(InboundRequests::class)->sweepHeld();
    expect(AgentInbound::where('state', 'held')->count())->toBe(0);
});

it('lets a participant ask the opener back with thread.ask and records the answer', function () {
    agentMeshThrOpen();
    $thread = agentMeshThrRow('thread-0001');
    $threads = app(AgentThreads::class);
    $first = $threads->askOpener($thread->id, 'Which acceptance criteria apply?');
    $second = $threads->askOpener($thread->id, 'And the edge cases?');

    expect($first->status)->toBe('pending')
        ->and(agentMeshThrSent('agent.ask', fn ($p, $to) => $to === AGENT_MESH_THR_OPENER && $p['capability'] === 'thread.ask'
            && $p['thread_id'] === 'thread-0001' && $p['turn'] === 1))->toBeTrue()
        ->and(agentMeshThrSent('agent.ask', fn ($p) => $p['corr_id'] === $second->corrId && $p['turn'] === 2))->toBeTrue();

    agentMeshThrFrame(AGENT_MESH_THR_OPENER, 'agent.answer', [
        'corr_id' => $first->corrId, 'thread_id' => 'thread-0001', 'turn' => 1, 'status' => 'answered', 'text' => 'AC-1 and AC-2',
    ]);
    expect(DB::table('agent_thread_turns')->where('agent_thread_id', $thread->id)->where('direction', 'in')->value('text'))->toBe('AC-1 and AC-2');

    $threads->stop($thread->id);
    expect($threads->askOpener($thread->id, 'more?')->status)->toBe('closed');
});

it('answers a participant thread.ask from the opener materials end to end', function () {
    app(ThreadMaterials::class)->register('spec', fn (AgentThread $t, string $q) => ['text' => "spec says: {$q}"], model: false);
    $opener = new ProjectRef('tracker', 'p-own', AGENT_MESH_THR_SELF);
    app(ProjectRoster::class)->publish($opener, 'Own', null, [['endpoint_id' => AGENT_MESH_THR_OTHER]]);
    $thread = app(AgentThreads::class)->open($opener, ['code@'.AGENT_MESH_THR_OTHER], 'Audit', ['max_turns' => 4, 'max_wall_s' => 600], 'spec:m');
    $sent = Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.thread_open')->first()[0];
    $open = json_decode($sent['payload'], true);

    $ask = ['corr_id' => 'corr-participant-ask', 'thread_id' => $open['thread_id'], 'turn' => 1, 'capability' => 'thread.ask',
        'project_ref' => $open['project_ref'], 'question' => 'AC?', 'args' => (object) []];
    agentMeshThrFrame(AGENT_MESH_THR_OTHER, 'agent.ask', $ask);

    expect(agentMeshThrSent('agent.answer', fn ($p, $to) => $to === AGENT_MESH_THR_OTHER && $p['corr_id'] === 'corr-participant-ask'
        && $p['text'] === 'spec says: AC?'))->toBeTrue()
        ->and($thread->refresh()->state)->toBe('live');
});
