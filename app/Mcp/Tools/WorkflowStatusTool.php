<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Answering\PeerProvenance;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

#[IsReadOnly]
class WorkflowStatusTool extends Tool
{
    protected string $name = 'workflow.status';

    protected string $description = 'Shows a multi-agent workflow\'s status, active step, stepper progress, and step output history.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID of the workflow'),
            'task_id' => $schema->integer()->description('ID of the local task linked to the workflow'),
        ];
    }

    public function handle(Request $request): Response
    {
        $uuid = $request->get('workflow_uuid');
        $taskId = $request->get('task_id');

        $workflow = null;
        if ($uuid) {
            $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        } elseif ($taskId) {
            $task = WorkspaceTask::find($taskId);
            if ($task && $task->workflow_id) {
                $workflow = WorkspaceWorkflow::find($task->workflow_id);
            }
        }

        if (! $workflow) {
            return Response::error('Workflow not found. Provide a valid workflow_uuid or task_id.');
        }
        PeerProvenance::markIfCarried([$workflow]);

        $steps = $workflow->steps ?? [];
        $stepper = array_map(function ($s, $idx) {
            $icon = match ($s['status']) {
                'completed' => '[v]',
                'in_progress' => '[*]',
                'failed' => '[x]',
                default => '[ ]',
            };

            return "{$icon} Step ".($idx + 1).": {$s['title']} ({$s['role']}) -> {$s['status']}";
        }, $steps, array_keys($steps));

        return Response::json([
            'ok' => true,
            'workflow' => [
                'uuid' => $workflow->uuid,
                'title' => $workflow->title,
                'status' => $workflow->status,
                'current_step_index' => $workflow->current_step_index,
                'total_steps' => $workflow->totalSteps(),
                'current_step' => $workflow->currentStep(),
                'stepper_summary' => implode("\n", $stepper),
                'context' => $workflow->context,
            ],
        ]);
    }
}
