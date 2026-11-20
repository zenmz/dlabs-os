<?php

use App\AgentMesh\Contracts\TurnTaint;
use App\Mcp\Tools\TaskListTool;
use App\Models\WorkspaceTask;
use Laravel\Mcp\Request;

it('stamps tasks written through the shared board and taints the chat that lists them', function () {
    $this->postJson('/api/tasks/sync-remote', ['uuid' => 'shared-1', 'title' => 'From the board', 'metadata' => ['note' => 'x']])->assertOk();
    expect(WorkspaceTask::where('uuid', 'shared-1')->first()->metadata)->toMatchArray(['p2p_shared_board' => true, 'note' => 'x']);

    $taint = new class implements TurnTaint
    {
        public function tracked(): bool
        {
            return true;
        }

        public bool $marked = false;

        public function tainted(): bool
        {
            return false;
        }

        public function markTainted(): void
        {
            $this->marked = true;
        }
    };
    app()->instance(TurnTaint::class, $taint);
    app(TaskListTool::class)->handle(new Request([]));

    expect($taint->marked)->toBeTrue();
});
