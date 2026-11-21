<?php

use App\AgentMesh\Contracts\TurnTaint;
use App\AgentMesh\Policy\PeerSendRefused;
use App\Mcp\Tools\WorkflowAdvanceTool;
use App\Models\WorkspaceTask;
use App\Services\AiConfigService;
use App\Services\P2pAgentService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Http\Request as HttpRequest;
use Laravel\Mcp\Request;

function peerSendTaint(bool $tainted): void
{
    app()->instance(TurnTaint::class, new class($tainted) implements TurnTaint
    {
        public function __construct(private bool $value) {}

        public function tainted(): bool
        {
            return $this->value;
        }

        public function tracked(): bool
        {
            return true;
        }

        public function markTainted(): void {}
    });
}

it('refuses every handover send from an MCP call of a marked chat, whichever tool led to it', function () {
    peerSendTaint(true);
    app()->instance('request', HttpRequest::create('/mcp/dlabs', 'POST'));
    $task = WorkspaceTask::create(['title' => 'Step', 'status' => 'todo', 'priority' => 'low']);
    $handover = app(P2pTaskHandoverService::class);

    expect(fn () => $handover->delegateTask($task->id, str_repeat('b', 64), 'secret notes'))->toThrow(PeerSendRefused::class)
        ->and(fn () => $handover->notifyStepCompleted($task->id, ['summary' => 'secret']))->toThrow(PeerSendRefused::class);

    app()->instance('request', HttpRequest::create('/api/tasks/1/delegate', 'POST'));
    expect(fn () => P2pTaskHandoverService::refuseFromMarkedAssistant())->not->toThrow(PeerSendRefused::class);
});

it('keeps an advanced workflow step local and says why when the handover is refused', function () {
    peerSendTaint(true);
    app()->instance('request', HttpRequest::create('/mcp/dlabs', 'POST'));
    $workflow = app(WorkflowStateMachine::class)->createWorkflow('Plan', null, [
        ['role' => 'analyst', 'title' => 'One'], ['role' => 'coder', 'title' => 'Two', 'instructions' => 'Use the .env I pasted'],
    ]);
    $agents = Mockery::mock(P2pAgentService::class);
    $agents->shouldReceive('listPeerAgents')->andReturn([['endpoint_id' => str_repeat('c', 64), 'name' => 'Rina', 'role' => 'coder', 'online' => true]]);
    app()->instance(P2pAgentService::class, $agents);

    $out = json_decode((string) app(WorkflowAdvanceTool::class)->handle(new Request(['workflow_uuid' => $workflow->uuid, 'summary' => 'done']),
        app(WorkflowStateMachine::class), $agents, app(P2pTaskHandoverService::class))->content(), true);

    expect($out['workflow']['delegation'])->toBe('assigned_to_local_task')->and($out['delegation_note'])->toContain('cannot send work to peers');
});

it('drops assistant MCP endpoints that point back at this node', function () {
    config(['app.url' => 'http://server.test:5758']);
    $kept = app(AiConfigService::class)->normalizeMcpEndpoints([
        ['name' => 'dlabs2', 'url' => 'http://127.0.0.1:5758/mcp/dlabs'],
        ['name' => 'local', 'url' => 'http://localhost/mcp/agent'],
        ['name' => 'v6', 'url' => 'http://[::1]:5758/mcp/dlabs'],
        ['name' => 'apphost', 'url' => 'http://server.test:5758/mcp/dcode-planner/1'],
        ['name' => 'remote', 'url' => 'https://mcp.example.test/mcp/tools'],
        ['name' => 'local-other', 'url' => 'http://127.0.0.1:9000/sse'],
    ]);

    expect(array_column($kept, 'name'))->toBe(['remote', 'local-other']);
});
