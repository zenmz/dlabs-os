<?php

use App\AgentMesh\Contracts\TurnTaint;
use App\AgentMesh\Policy\Defaults;
use App\Mcp\Tools\P2pConnectPairingTool;
use App\Mcp\Tools\P2pListPeerAgentsTool;
use App\Mcp\Tools\TaskDelegateTool;
use App\Mcp\Tools\TaskListTool;
use App\Models\WorkspaceTask;
use App\Services\P2pAgentService;
use Laravel\Mcp\Request;

function agentMeshTaint(bool $tainted): object
{
    $taint = new class($tainted) implements TurnTaint
    {
        public function tracked(): bool
        {
            return true;
        }

        public bool $marked = false;

        public function __construct(public bool $value) {}

        public function tainted(): bool
        {
            return $this->value;
        }

        public function markTainted(): void
        {
            $this->marked = true;
        }
    };
    app()->instance(TurnTaint::class, $taint);

    return $taint;
}

it('reports no peer content when no assistant binds TurnTaint', function () {
    app()->offsetUnset(TurnTaint::class);

    expect(Defaults::taint()->tainted())->toBeFalse();
});

it('refuses pairing and task delegation from a chat that holds member data', function () {
    agentMeshTaint(true);

    $pair = app(P2pConnectPairingTool::class)->handle(new Request(['pin_or_token' => '123456']));
    $delegate = app(TaskDelegateTool::class)->handle(new Request(['id' => 1, 'peer' => 'Rina']));

    expect($pair->isError())->toBeTrue()->and((string) $pair->content())->toContain('cannot pair')
        ->and($delegate->isError())->toBeTrue()->and((string) $delegate->content())->toContain('cannot send tasks');
});

it('marks the chat when it lists peer agents or tasks that came from peers', function () {
    $taint = agentMeshTaint(false);
    WorkspaceTask::create(['title' => 'Local only', 'status' => 'todo', 'priority' => 'low']);
    app(TaskListTool::class)->handle(new Request([]));
    expect($taint->marked)->toBeFalse();

    WorkspaceTask::create(['title' => 'From Rina', 'status' => 'todo', 'priority' => 'low', 'metadata' => ['p2p_task_ref' => 't-1']]);
    app(TaskListTool::class)->handle(new Request([]));
    expect($taint->marked)->toBeTrue();

    $taint = agentMeshTaint(false);
    $agent = Mockery::mock(P2pAgentService::class);
    $agent->shouldReceive('listPeerAgents')->andReturn([['name' => 'Rina', 'role' => 'dev']]);
    app()->instance(P2pAgentService::class, $agent);
    app(P2pListPeerAgentsTool::class)->handle(new Request([]));
    expect($taint->marked)->toBeTrue();
});
