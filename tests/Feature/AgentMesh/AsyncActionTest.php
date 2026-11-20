<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_ASY_SELF = 'a8000000000000000000000000000000000000000000000000000000000000a8';
const AGENT_MESH_ASY_PEER = 'b8000000000000000000000000000000000000000000000000000000000000b8';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_ASY_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [['endpoint_id' => AGENT_MESH_ASY_PEER]]]),
    ]);
    app(ProjectRoster::class)->receive(AGENT_MESH_ASY_SELF, [
        'project_ref' => (new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF))->toArray(), 'version' => 1, 'title' => 'P',
        'repo_hint' => null, 'members' => [['endpoint_id' => AGENT_MESH_ASY_PEER]],
    ]);
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [
        new Capability('code.audit_repo', 'action', false, 'x', [], fn ($call) => AgentResult::pending($call->corrId)),
    ]));
});

function agentMeshAsyRequest(): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.action_request', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'm-1',
        'payload' => json_encode([
            'corr_id' => 'corr-async-1', 'capability' => 'code.audit_repo',
            'project_ref' => (new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF))->toArray(), 'args' => (object) [],
        ]),
    ]));
}

function agentMeshAsyResults(): array
{
    return Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.action_result')
        ->map(fn ($pair) => json_decode($pair[0]['payload'], true))->values()->all();
}

it('keeps an approved action that returns pending running, and completes it once from the package', function () {
    agentMeshAsyRequest();
    expect(app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1'))->toBe(['status' => 'running'])
        ->and(AgentInbound::first()->state)->toBe('running_async')
        ->and(agentMeshAsyResults())->toBe([]);

    $queue = app(ApprovalQueue::class);
    $done = new AgentResult('done', 'corr-async-1', ['summary' => 'audited', 'artifacts' => ['findings' => []]]);
    expect($queue->complete(AGENT_MESH_ASY_PEER, 'corr-async-1', 'code.audit_repo', $done))->toBeTrue()
        ->and($queue->complete(AGENT_MESH_ASY_PEER, 'corr-async-1', 'code.audit_repo', $done))->toBeFalse();

    $results = agentMeshAsyResults();
    expect($results)->toHaveCount(1)->and($results[0]['status'])->toBe('done')->and($results[0]['summary'])->toBe('audited')
        ->and(AgentAuditEntry::where('corr_id', 'corr-async-1')->value('result'))->toBe('done');
});

it('fails an asynchronous action that runs past the configured maximum', function () {
    config(['agent_mesh.async_max_minutes' => 30]);
    agentMeshAsyRequest();
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');
    $this->travel(31)->minutes();
    app(AgentMeshSweeper::class)->tick();

    expect(AgentInbound::first()->state)->toBe('failed')
        ->and(agentMeshAsyResults()[0]['status'])->toBe('failed');
});

it('emits AgentResultReceived once when the package completes an owner-side pending invoke', function () {
    Event::fake([AgentResultReceived::class]);
    $registry = app(AgentRegistry::class);
    $pending = $registry->invoke('code.audit_repo', [], Caller::owner(), 'corr-local-1');
    expect($pending->status)->toBe('pending');

    expect($registry->complete('corr-local-1', 'code.audit_repo', new AgentResult('done', 'corr-local-1', ['summary' => 'ok'])))->toBeTrue()
        ->and($registry->complete('corr-local-1', 'code.audit_repo', new AgentResult('done', 'corr-local-1')))->toBeFalse()
        ->and($registry->complete('corr-unknown', 'code.audit_repo', new AgentResult('done', 'corr-unknown')))->toBeFalse();
    Event::assertDispatchedTimes(AgentResultReceived::class, 1);
});

it('times out an owner-side pending invoke in the sweeper', function () {
    Event::fake([AgentResultReceived::class]);
    config(['agent_mesh.async_max_minutes' => 10]);
    app(AgentRegistry::class)->invoke('code.audit_repo', [], Caller::owner(), 'corr-local-2');
    $this->travel(11)->minutes();
    app(AgentMeshSweeper::class)->tick();

    Event::assertDispatched(AgentResultReceived::class, fn ($e) => $e->corrId === 'corr-local-2' && $e->status === 'failed');
});

it('completes only for the capability that is running', function () {
    agentMeshAsyRequest();
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');

    expect(app(ApprovalQueue::class)->complete(AGENT_MESH_ASY_PEER, 'corr-async-1', 'code.other', new AgentResult('done', 'corr-async-1')))->toBeFalse()
        ->and(app(AgentRegistry::class)->complete('corr-async-1', 'code.audit_repo', new AgentResult('done', 'corr-async-1')))->toBeFalse()
        ->and(AgentInbound::first()->state)->toBe('running_async');
});

it('ends a completion interrupted mid-way as failed, never back in the queue', function () {
    agentMeshAsyRequest();
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');
    AgentInbound::query()->update(['state' => 'completing']);
    $this->travel(11)->minutes();
    app(ApprovalQueue::class)->recoverStuck();

    expect(AgentInbound::first()->state)->toBe('failed');
});

it('rejects a reused owner corr_id', function () {
    $registry = app(AgentRegistry::class);
    $registry->invoke('code.audit_repo', [], Caller::owner(), 'corr-reuse');

    $registry->invoke('code.audit_repo', [], Caller::owner(), 'corr-reuse');
})->throws(InvalidArgumentException::class);

it('turns a pending result from a read capability into failed', function () {
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [
        new Capability('code.activity', 'read', false, 'x', [], fn ($call) => AgentResult::pending($call->corrId)),
    ]));

    expect(app(AgentRegistry::class)->invoke('code.activity', [], Caller::owner())->status)->toBe('failed');
});

it('uses the capability async limit, ending past it with failed / expired', function () {
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [
        new Capability('code.audit_repo', 'action', false, 'x', [], fn ($call) => AgentResult::pending($call->corrId), [], 60 * 24 * 7),
    ]));
    agentMeshAsyRequest();
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');
    $this->travel(5)->days();
    app(AgentMeshSweeper::class)->tick();
    expect(AgentInbound::first()->state)->toBe('running_async');

    $this->travel(2)->days();
    $this->travel(2)->minutes();
    app(AgentMeshSweeper::class)->tick();
    expect(AgentInbound::first()->state)->toBe('failed')
        ->and(agentMeshAsyResults()[0])->toMatchArray(['status' => 'failed', 'reason' => 'expired']);
});

it('expires an owner-side pending invoke by its capability limit with reason expired', function () {
    Event::fake([AgentResultReceived::class]);
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [
        new Capability('code.audit_repo', 'action', false, 'x', [], fn ($call) => AgentResult::pending($call->corrId), [], 600),
    ]));
    app(AgentRegistry::class)->invoke('code.audit_repo', [], Caller::owner(), 'corr-local-3');
    $this->travel(300)->minutes();
    expect(app(AgentRegistry::class)->expireLocal())->toBe(0);

    $this->travel(301)->minutes();
    expect(app(AgentRegistry::class)->expireLocal())->toBe(1);
    Event::assertDispatched(AgentResultReceived::class, fn ($e) => $e->corrId === 'corr-local-3' && $e->status === 'failed' && $e->reason === 'expired');
});

it('announces the async limit on action cards and the asker expires its request by it', function () {
    expect(app(AgentRegistry::class)->capability('code.audit_repo')->announced())->toBe(['id' => 'code.audit_repo', 'mode' => 'action', 'model' => false, 'async_max_minutes' => 240]);

    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.card', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'card-1',
        'payload' => json_encode(['agent' => 'cal', 'capabilities' => [['id' => 'cal.propose_slot', 'mode' => 'action', 'model' => false, 'async_max_minutes' => 60 * 24 * 7]]]),
    ]));
    expect(app(PeerCards::class)->find(AGENT_MESH_ASY_PEER, 'cal.propose_slot')['async_max_minutes'])->toBe(10080);

    Event::fake([AgentResultReceived::class]);
    $sent = app(AgentMeshClient::class)->requestAction(AGENT_MESH_ASY_PEER, 'cal.propose_slot', new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF));
    $deadline = AgentOutbound::find($sent->corrId)->deadline_at;
    expect($deadline->timestamp)->toBe(now()->addDays(ApprovalQueue::EXPIRY_DAYS)->addMinutes(10080)->addHours(InboundRequests::WAIT_HOURS + AgentMessages::DELIVERY_GRACE_HOURS)->timestamp);
    $payload = json_decode(Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.action_request')->first()[0]['payload'], true);
    expect($payload['deadline'])->toBe($deadline->timestamp);

    $this->travelTo($deadline->copy()->subMinute());
    expect(app(AgentMeshClient::class)->expireOutbound())->toBe(0);

    $this->travelTo($deadline->copy()->addMinute());
    expect(app(AgentMeshClient::class)->expireOutbound())->toBe(1)
        ->and(AgentOutbound::find($sent->corrId))->status->toBe('failed')->reason->toBe('expired');
    Event::assertDispatched(AgentResultReceived::class, fn ($e) => $e->corrId === $sent->corrId && $e->reason === 'expired');
});

it('drops only the capability whose async limit is out of range, keeping the rest of the card', function () {
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.card', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'card-2',
        'payload' => json_encode(['agent' => 'cal', 'capabilities' => [
            ['id' => 'cal.propose_slot', 'mode' => 'action', 'model' => false, 'async_max_minutes' => 0],
            ['id' => 'cal.availability', 'mode' => 'read', 'model' => false],
        ]]),
    ]));

    expect(app(PeerCards::class)->find(AGENT_MESH_ASY_PEER, 'cal.propose_slot'))->toBeNull()
        ->and(app(PeerCards::class)->find(AGENT_MESH_ASY_PEER, 'cal.availability'))->not->toBeNull();
});

it('sends the action result only after the surrounding transaction commits', function () {
    agentMeshAsyRequest();
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');

    $inside = null;
    DB::transaction(function () use (&$inside) {
        app(ApprovalQueue::class)->complete(AGENT_MESH_ASY_PEER, 'corr-async-1', 'code.audit_repo', new AgentResult('done', 'corr-async-1'));
        $inside = count(agentMeshAsyResults());
    });

    expect($inside)->toBe(0)->and(agentMeshAsyResults())->toHaveCount(1);
});

it('sends nothing when the transaction completing the action rolls back', function () {
    agentMeshAsyRequest();
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');

    try {
        DB::transaction(function () {
            app(ApprovalQueue::class)->complete(AGENT_MESH_ASY_PEER, 'corr-async-1', 'code.audit_repo', new AgentResult('done', 'corr-async-1'));
            throw new RuntimeException('rollback');
        });
    } catch (RuntimeException) {
    }

    expect(agentMeshAsyResults())->toBe([])->and(AgentInbound::first()->state)->toBe('running_async');
});

it('dispatches the owner-side result only after the surrounding transaction commits', function () {
    Event::fake([AgentResultReceived::class]);
    app(AgentRegistry::class)->invoke('code.audit_repo', [], Caller::owner(), 'corr-local-4');

    DB::transaction(function () {
        app(AgentRegistry::class)->complete('corr-local-4', 'code.audit_repo', new AgentResult('done', 'corr-local-4'));
        Event::assertNotDispatched(AgentResultReceived::class);
    });

    Event::assertDispatchedTimes(AgentResultReceived::class, 1);
});

function agentMeshAsyRequestWithDeadline(int|Closure $deadline): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.action_request', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'm-dl',
        'payload' => json_encode([
            'corr_id' => 'corr-async-1', 'capability' => 'code.audit_repo', 'deadline' => $deadline instanceof Closure ? $deadline() : $deadline,
            'project_ref' => (new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF))->toArray(), 'args' => (object) [],
        ]),
    ]));
}

it('refuses to start an action past the deadline the asker sent', function () {
    agentMeshAsyRequestWithDeadline(now()->addHour()->timestamp);
    $this->travel(2)->hours();

    expect(app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1'))->toMatchArray(['status' => 'rejected', 'reason' => 'expired'])
        ->and(agentMeshAsyResults()[0])->toMatchArray(['status' => 'rejected', 'reason' => 'expired']);
});

it('stops a running action at the asker deadline even when its own limit is longer', function () {
    agentMeshAsyRequestWithDeadline(now()->addMinutes(30)->timestamp);
    app(ApprovalQueue::class)->approve(AGENT_MESH_ASY_PEER, 'corr-async-1');
    $this->travel(20)->minutes();
    expect(app(ApprovalQueue::class)->expireAsync())->toBe(0);

    $this->travel(15)->minutes();
    expect(app(ApprovalQueue::class)->expireAsync())->toBe(1)
        ->and(agentMeshAsyResults()[0])->toMatchArray(['status' => 'failed', 'reason' => 'expired']);
});

it('drops a deadline that is not a positive integer', function () {
    agentMeshAsyRequestWithDeadline(0);

    expect(AgentInbound::count())->toBe(0);
});

it('applies a done that arrives after the asker expired the request, and audits it', function () {
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.card', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'card-3',
        'payload' => json_encode(['agent' => 'cal', 'capabilities' => [['id' => 'cal.propose_slot', 'mode' => 'action', 'model' => false, 'async_max_minutes' => 60]]]),
    ]));
    $sent = app(AgentMeshClient::class)->requestAction(AGENT_MESH_ASY_PEER, 'cal.propose_slot', new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF));
    $this->travelTo(AgentOutbound::find($sent->corrId)->deadline_at->copy()->addMinute());
    app(AgentMeshClient::class)->expireOutbound();

    Event::fake([AgentResultReceived::class]);
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.action_result', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'late-1',
        'payload' => json_encode(['corr_id' => $sent->corrId, 'status' => 'done', 'summary' => 'Slot booked']),
    ]));

    expect(AgentOutbound::find($sent->corrId))->status->toBe('done')->reason->toBeNull()
        ->and(AgentAuditEntry::query()->where('corr_id', $sent->corrId)->value('decision'))->toBe('late_result');
    Event::assertDispatched(AgentResultReceived::class, fn ($e) => $e->corrId === $sent->corrId && $e->status === 'done');
});

it('drops a deadline outside the range an asker can send, before it reaches the datetime column', function (int $deadline) {
    agentMeshAsyRequestWithDeadline($deadline);

    expect(AgentInbound::count())->toBe(0);
})->with([
    'max int' => [PHP_INT_MAX],
    'year 10000' => [253402300800],
    'beyond the longest window' => [fn () => now()->addDays(60)->timestamp],
]);

it('accepts the longest deadline an asker can send', function () {
    agentMeshAsyRequestWithDeadline(AgentMessages::actionDeadline(Capability::ASYNC_MAX_MINUTES)->timestamp);

    expect(AgentInbound::count())->toBe(1)->and(AgentInbound::first()->deadline_at)->not->toBeNull();
});

it('replaces only its own local expiry, and only once', function () {
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.card', 'sender' => AGENT_MESH_ASY_PEER, 'id' => 'card-4',
        'payload' => json_encode(['agent' => 'cal', 'capabilities' => [['id' => 'cal.propose_slot', 'mode' => 'action', 'model' => false, 'async_max_minutes' => 60]]]),
    ]));
    $client = app(AgentMeshClient::class);
    $mine = $client->requestAction(AGENT_MESH_ASY_PEER, 'cal.propose_slot', new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF));
    $theirs = $client->requestAction(AGENT_MESH_ASY_PEER, 'cal.propose_slot', new ProjectRef('tracker', 'p', AGENT_MESH_ASY_SELF));
    $result = fn (string $corr, string $status, string $id) => event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'agent.action_result', 'sender' => AGENT_MESH_ASY_PEER, 'id' => $id,
        'payload' => json_encode(['corr_id' => $corr, 'status' => $status] + ($status === 'failed' ? ['reason' => 'expired'] : [])),
    ]));

    $result($theirs->corrId, 'failed', 'r-1');
    $this->travelTo(AgentOutbound::find($mine->corrId)->deadline_at->copy()->addMinute());
    $client->expireOutbound();
    expect(AgentOutbound::find($mine->corrId)->expired_locally)->toBeTrue();

    $result($mine->corrId, 'done', 'r-2');
    $result($mine->corrId, 'rejected', 'r-3');
    $result($theirs->corrId, 'done', 'r-4');

    expect(AgentOutbound::find($mine->corrId))->status->toBe('done')->expired_locally->toBeFalse()
        ->and(AgentOutbound::find($theirs->corrId)->status)->toBe('failed');
});

it('answers rejected / expired to a request whose deadline already passed, without storing it', function () {
    agentMeshAsyRequestWithDeadline(fn () => now()->subHour()->timestamp);

    expect(AgentInbound::count())->toBe(0)
        ->and(agentMeshAsyResults()[0])->toMatchArray(['status' => 'rejected', 'reason' => 'expired']);
});

it('refuses a blocked sender before saying its request expired', function () {
    app(ContactOverrides::class)->deny(AGENT_MESH_ASY_PEER);
    agentMeshAsyRequestWithDeadline(fn () => now()->subHour()->timestamp);

    expect(agentMeshAsyResults()[0])->toMatchArray(['status' => 'rejected', 'reason' => 'blocked']);
});
