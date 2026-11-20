<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentInbound;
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
