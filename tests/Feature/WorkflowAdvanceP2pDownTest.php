<?php

use App\Mcp\Tools\WorkflowAdvanceTool;
use App\Services\P2pAgentService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Http\Client\ConnectionException;
use Laravel\Mcp\Request;

beforeEach(function () {
    $agents = Mockery::mock(P2pAgentService::class);
    $agents->shouldReceive('listPeerAgents')->andThrow(new ConnectionException('p2pd is down'));
    app()->instance(P2pAgentService::class, $agents);
    $this->workflow = app(WorkflowStateMachine::class)->createWorkflow('Plan', null, [
        ['role' => 'analyst', 'title' => 'One'], ['role' => 'coder', 'title' => 'Two'], ['role' => 'qa', 'title' => 'Three'],
    ]);
});

it('advances a workflow from the desktop while p2pd is down, keeping the next step local', function () {
    $this->postJson("/api/workspace/workflows/{$this->workflow->uuid}/advance", ['summary' => 'done'])
        ->assertOk()->assertJsonPath('ok', true)->assertJsonPath('workflow.current_step_index', 1);
});

it('advances a workflow over MCP while p2pd is down', function () {
    $out = json_decode((string) app(WorkflowAdvanceTool::class)->handle(new Request(['workflow_uuid' => $this->workflow->uuid, 'summary' => 'done']),
        app(WorkflowStateMachine::class), app(P2pAgentService::class), app(P2pTaskHandoverService::class))->content(), true);

    expect($out['ok'])->toBeTrue()->and($out['workflow']['delegation'])->toBe('assigned_to_local_task');
});
