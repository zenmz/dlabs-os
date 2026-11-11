<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class WorkflowStatusTool extends Tool
{
    protected string $name = 'workflow.status';

    protected string $description = 'Melihat status alur kerja multi-agen, tahapan aktif, progress stepper, dan riwayat output langkah.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID alur kerja'),
            'task_id' => $schema->integer()->description('ID tugas lokal yang terkait dengan alur kerja'),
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
            return Response::error('Alur kerja tidak ditemukan. Berikan workflow_uuid atau task_id yang valid.');
        }

        $steps = $workflow->steps ?? [];
        $stepper = array_map(function ($s, $idx) use ($workflow) {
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
