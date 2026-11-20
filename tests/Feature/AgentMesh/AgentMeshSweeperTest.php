<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_SWP_PEER = 'b6000000000000000000000000000000000000000000000000000000000000b6';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => str_repeat('a', 64)]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);
});

function agentMeshSwpRow(array $overrides = []): AgentInbound
{
    return AgentInbound::create($overrides + [
        'sender' => AGENT_MESH_SWP_PEER, 'corr_id' => 'corr-'.bin2hex(random_bytes(4)), 'kind' => 'action',
        'capability' => 'tracker.plant', 'project_key' => (new ProjectRef('t', 'p', AGENT_MESH_SWP_PEER))->key(),
        'project_ref' => (new ProjectRef('t', 'p', AGENT_MESH_SWP_PEER))->toArray(), 'args' => [], 'args_hash' => 'h',
        'state' => 'pending_approval',
    ]);
}

it('runs every housekeeping step from the agent:sweep command', function () {
    $this->artisan('agent:sweep')->assertSuccessful()->expectsOutputToContain('resent');
});

it('puts a decision left in deciding by a crash back into the queue', function () {
    $row = agentMeshSwpRow(['state' => 'deciding']);
    $this->travel(11)->minutes();

    expect(app(ApprovalQueue::class)->recoverStuck())->toBe(1)
        ->and($row->refresh()->state)->toBe('pending_approval');
});

it('resends a stored reply that never left the node', function () {
    $row = agentMeshSwpRow(['state' => 'rejected', 'reply' => ['type' => 'agent.action_result', 'payload' => ['corr_id' => 'x', 'status' => 'rejected']]]);
    $this->travel(2)->minutes();

    expect(app(AgentMeshSweeper::class)->resendUnsent())->toBe(1)
        ->and($row->refresh()->reply_sent_at)->not->toBeNull();
    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['recipient'] === AGENT_MESH_SWP_PEER);
});

it('prunes audit entries past retention', function () {
    $log = app(AgentAuditLog::class);
    $log->record(['sender' => AGENT_MESH_SWP_PEER, 'kind' => 'ask', 'decision' => 'answered']);
    $this->travel(91)->days();
    $log->record(['sender' => AGENT_MESH_SWP_PEER, 'kind' => 'ask', 'decision' => 'answered']);

    expect($log->prune())->toBe(1)->and(AgentAuditEntry::count())->toBe(1)
        ->and($log->prune(maxRows: 0))->toBe(1);
});

it('ends an action interrupted while running as failed and never runs it again', function () {
    $row = agentMeshSwpRow(['state' => 'running']);
    $this->travel(11)->minutes();
    app(ApprovalQueue::class)->recoverStuck();

    expect($row->refresh()->state)->toBe('failed');
    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && json_decode($r['payload'], true)['status'] === 'failed');
});

it('skips a queued read another sweep already claimed', function () {
    $row = agentMeshSwpRow(['kind' => 'ask', 'capability' => 'tracker.summary', 'state' => 'answering']);

    expect(app(InboundRequests::class)->retryQueued())->toBe(0)
        ->and($row->refresh()->state)->toBe('answering');
});

it('keeps audit entries that carry an owner decision when pruning', function () {
    $log = app(AgentAuditLog::class);
    $log->record(['sender' => AGENT_MESH_SWP_PEER, 'kind' => 'action', 'decision' => 'queued', 'corr_id' => 'c-own']);
    $log->complete(AGENT_MESH_SWP_PEER, 'c-own', ['owner_decision' => 'approved']);
    $this->travel(200)->days();

    expect($log->prune())->toBe(0)->and(AgentAuditEntry::count())->toBe(1);
});

it('prunes dead letters older than 30 days', function () {
    foreach ([31, 29] as $days) {
        DB::table('p2p_mailbox_dead_letters')->insert(['app' => 'dagent', 'item_id' => "i-{$days}", 'error' => 'x', 'failures' => 5,
            'first_failed_at' => now()->subDays($days + 1), 'parked_at' => now()->subDays($days)]);
    }

    expect(app(AgentMeshSweeper::class)->tick()['dead_letters_pruned'])->toBe(1)
        ->and(DB::table('p2p_mailbox_dead_letters')->pluck('item_id')->all())->toBe(['i-29']);
});
