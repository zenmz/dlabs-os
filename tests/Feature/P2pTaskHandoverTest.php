<?php

use App\AgentMesh\Contracts\TurnTaint;
use App\AgentMesh\Policy\AgentPolicy;
use App\Events\P2pInboundEvent;
use App\Mcp\Tools\P2pListPeerAgentsTool;
use App\Mcp\Tools\TaskDelegateTool;
use App\Models\WorkspaceTask;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Services\P2pTaskHandoverService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request as McpRequest;

uses(RefreshDatabase::class);

const HANDOVER_SELF = 'aa000000000000000000000000000000000000000000000000000000000000aa';
const HANDOVER_PEER = 'bb000000000000000000000000000000000000000000000000000000000000bb';

beforeEach(function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    (new ReflectionProperty(P2pAgentService::class, 'selfIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    app()->instance(AgentPolicy::class, Mockery::mock(AgentPolicy::class, ['decideLegacy' => null]));
});

it('delegates a local task to a peer via P2pTaskHandoverService', function () {
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => HANDOVER_SELF]),
        'p2pd.test/crdt/contacts*' => Http::response([
            'contacts' => [
                ['endpoint_id' => HANDOVER_PEER, 'nickname' => 'BobPeer'],
            ],
        ]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);

    $task = WorkspaceTask::create([
        'title' => 'Buat arsitektur P2P',
        'description' => 'Susun spesifikasi transport mailbox',
        'status' => 'todo',
        'priority' => 'high',
    ]);

    $service = app(P2pTaskHandoverService::class);
    $result = $service->delegateTask($task->id, HANDOVER_PEER, 'Mohon review spesifikasinya');

    expect($result['ok'])->toBeTrue();
    expect($result['recipient_endpoint_id'])->toBe(HANDOVER_PEER);

    $task->refresh();
    expect($task->metadata['p2p_delegated']['recipient_endpoint_id'])->toBe(HANDOVER_PEER);
    expect($task->metadata['p2p_delegated']['status'])->toBe('dispatched');

    Http::assertSent(function (Request $request) {
        return str_contains($request->url(), '/mailbox/send')
            && $request['recipient'] === HANDOVER_PEER
            && $request['app'] === 'dagent'
            && $request['type'] === 'task_handover';
    });
});

it('receives a handover task from a peer and records provenance', function () {
    Http::fake([
        'p2pd.test/crdt/contacts*' => Http::response([
            'contacts' => [
                ['endpoint_id' => HANDOVER_PEER, 'nickname' => 'BobPeer'],
            ],
        ]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);

    $handoverId = 'handover-test-uuid-123';
    $payloadData = [
        'handover_id' => $handoverId,
        'title' => 'Implementasi UI Kanban',
        'description' => 'Buat visual board untuk task',
        'priority' => 'urgent',
        'due_date' => '2026-11-20',
        'tags' => ['frontend'],
        'instructions' => 'Gunakan komponen Svelte',
        'origin' => [
            'endpoint_id' => HANDOVER_PEER,
            'agent_name' => 'Bob Agent',
            'agent_role' => 'architect',
            'timestamp' => now()->toISOString(),
        ],
    ];

    $event = new P2pInboundEvent([
        'type' => 'mailbox',
        'app' => 'dagent',
        'msg_type' => 'task_handover',
        'sender' => HANDOVER_PEER,
        'payload' => json_encode($payloadData),
    ]);

    Event::dispatch($event);

    $createdTask = WorkspaceTask::where('metadata->p2p_provenance->handover_id', $handoverId)->first();
    expect($createdTask)->not->toBeNull();
    expect($createdTask->title)->toBe('[Handover] Implementasi UI Kanban');
    expect($createdTask->priority)->toBe('urgent');
    expect($createdTask->tags)->toContain('p2p', 'handover', 'frontend');
    expect($createdTask->metadata['p2p_provenance']['origin_agent_role'])->toBe('architect');

    // make sure the ACK is sent back to the sender
    Http::assertSent(function (Request $request) {
        return str_contains($request->url(), '/mailbox/send')
            && $request['recipient'] === HANDOVER_PEER
            && $request['type'] === 'task_handover_ack';
    });

    // idempotency: a second dispatch must not create a new task
    Event::dispatch($event);
    expect(WorkspaceTask::where('metadata->p2p_provenance->handover_id', $handoverId)->count())->toBe(1);
});

it('rejects handover from an unknown contact', function () {
    Http::fake([
        'p2pd.test/crdt/contacts*' => Http::response([
            'contacts' => [],
        ]),
    ]);

    $event = new P2pInboundEvent([
        'type' => 'mailbox',
        'app' => 'dagent',
        'msg_type' => 'task_handover',
        'sender' => 'unknown-endpoint-id-000000000000000000000000000000000000000000000000',
        'payload' => json_encode([
            'handover_id' => 'fake-uuid',
            'title' => 'Malicious Task',
        ]),
    ]);

    Event::dispatch($event);

    expect(WorkspaceTask::count())->toBe(0);
});

it('updates the local task status on task_handover_ack', function () {
    $handoverId = 'ack-test-uuid-456';
    $task = WorkspaceTask::create([
        'title' => 'Tugas yang didelegasikan',
        'status' => 'todo',
        'metadata' => [
            'p2p_delegated' => [
                'handover_id' => $handoverId,
                'status' => 'dispatched',
            ],
        ],
    ]);

    $ackEvent = new P2pInboundEvent([
        'type' => 'mailbox',
        'app' => 'dagent',
        'msg_type' => 'task_handover_ack',
        'sender' => HANDOVER_PEER,
        'payload' => json_encode([
            'handover_id' => $handoverId,
            'received_task_id' => 99,
            'received_at' => now()->toISOString(),
        ]),
    ]);

    Event::dispatch($ackEvent);

    $task->refresh();
    expect($task->metadata['p2p_delegated']['status'])->toBe('acknowledged');
    expect($task->metadata['p2p_delegated']['received_task_id'])->toBe(99);
});

it('delegates a task via the REST endpoint POST /api/tasks/{task}/delegate', function () {
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => HANDOVER_SELF]),
        'p2pd.test/crdt/contacts*' => Http::response([
            'contacts' => [
                ['endpoint_id' => HANDOVER_PEER, 'nickname' => 'BobPeer'],
            ],
        ]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);

    $task = WorkspaceTask::create([
        'title' => 'Delegasi via REST',
        'status' => 'todo',
    ]);

    $this->postJson("/api/tasks/{$task->id}/delegate", [
        'peer' => HANDOVER_PEER,
        'instructions' => 'Tolong lanjutkan',
    ])->assertOk()->assertJson([
        'ok' => true,
        'recipient_endpoint_id' => HANDOVER_PEER,
    ]);
});

it('is executable through MCP tools task.delegate_to_peer and p2p.list_peer_agents', function () {
    app()->instance(TurnTaint::class, new class implements TurnTaint
    {
        public function tracked(): bool
        {
            return true;
        }

        public function tainted(): bool
        {
            return false;
        }

        public function markTainted(): void {}
    });
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => HANDOVER_SELF]),
        'p2pd.test/crdt/contacts*' => Http::response([
            'contacts' => [
                ['endpoint_id' => HANDOVER_PEER, 'nickname' => 'BobPeer'],
            ],
        ]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);

    $task = WorkspaceTask::create([
        'title' => 'Tugas MCP Delegasi',
        'status' => 'todo',
    ]);

    $delegateTool = app(TaskDelegateTool::class);
    $response = $delegateTool->handle(new McpRequest([
        'id' => $task->id,
        'peer' => HANDOVER_PEER,
    ]));

    $data = json_decode((string) $response->content(), true);
    expect($data['ok'])->toBeTrue();
    expect($data['recipient_endpoint_id'])->toBe(HANDOVER_PEER);

    $listTool = app(P2pListPeerAgentsTool::class);
    $listResponse = $listTool->handle(new McpRequest([]));
    $listData = json_decode((string) $listResponse->content(), true);
    expect($listData['count'])->toBe(1);
    expect($listData['agents'][0]['peer_name'])->toBe('BobPeer');
});
