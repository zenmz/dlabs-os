<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Services\P2pService;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_LEG_SELF = 'a4000000000000000000000000000000000000000000000000000000000000a4';
const AGENT_MESH_LEG_MEMBER = 'b4000000000000000000000000000000000000000000000000000000000000b4';
const AGENT_MESH_LEG_CONTACT = 'c4000000000000000000000000000000000000000000000000000000000000c4';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['agent_mesh.enabled' => true]);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_LEG_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [
            ['endpoint_id' => AGENT_MESH_LEG_MEMBER, 'nickname' => 'M'], ['endpoint_id' => AGENT_MESH_LEG_CONTACT, 'nickname' => 'C'],
        ]]),
    ]);
    app(ProjectRoster::class)->receive(AGENT_MESH_LEG_SELF, [
        'project_ref' => (new ProjectRef('tracker', 'p', AGENT_MESH_LEG_SELF))->toArray(), 'version' => 1, 'title' => 'P',
        'repo_hint' => null, 'members' => [['endpoint_id' => AGENT_MESH_LEG_SELF], ['endpoint_id' => AGENT_MESH_LEG_MEMBER]],
    ]);
});

function agentMeshLegFrame(string $type, string $sender, array $payload, string $id): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => $type, 'id' => $id, 'sender' => $sender, 'payload' => json_encode($payload),
    ]));
}

it('rejects a legacy handover from a contact without a shared project and accepts one from a member', function () {
    $handover = fn (string $id) => ['handover_id' => $id, 'title' => 'Task', 'description' => 'd', 'origin' => []];
    agentMeshLegFrame('task_handover', AGENT_MESH_LEG_CONTACT, $handover('h-1'), 'h-1');
    expect(WorkspaceTask::count())->toBe(0)
        ->and(AgentAuditEntry::where('kind', 'legacy_handover')->where('reason', 'not_member')->count())->toBe(1);

    agentMeshLegFrame('task_handover', AGENT_MESH_LEG_MEMBER, $handover('h-2'), 'h-2');
    expect(WorkspaceTask::count())->toBe(1);
});

it('leaves legacy handovers exactly as before while the mesh is off', function () {
    config(['agent_mesh.enabled' => false]);
    agentMeshLegFrame('task_handover', AGENT_MESH_LEG_CONTACT, ['handover_id' => 'h-off', 'title' => 'Task', 'description' => 'd', 'origin' => []], 'h-off');

    expect(WorkspaceTask::count())->toBe(1)
        ->and(AgentAuditEntry::count())->toBe(0);
});
