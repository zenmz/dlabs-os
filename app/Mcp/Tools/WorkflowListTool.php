<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Answering\PeerProvenance;
use App\Models\WorkspaceWorkflow;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

#[IsReadOnly]
class WorkflowListTool extends Tool
{
    protected string $name = 'workflow.list';

    protected string $description = 'Lists multi-agent workflows in the workspace (filter by status: active, completed, paused, failed).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'status' => $schema->string()->description('Workflow status filter: active, completed, paused, failed, or leave empty for all'),
        ];
    }

    public function handle(Request $request): Response
    {
        $query = WorkspaceWorkflow::query()->latest();

        $status = $request->get('status');
        if ($status && in_array($status, ['active', 'completed', 'paused', 'failed'], true)) {
            $query->where('status', $status);
        }

        $rows = $query->limit(50)->get();
        PeerProvenance::markIfCarried($rows);
        $workflows = $rows->map(function ($wf) {
            $cur = $wf->currentStep();

            return [
                'id' => $wf->id,
                'uuid' => $wf->uuid,
                'title' => $wf->title,
                'status' => $wf->status,
                'current_step_index' => $wf->current_step_index,
                'total_steps' => $wf->totalSteps(),
                'current_step_role' => $cur['role'] ?? null,
                'current_step_title' => $cur['title'] ?? null,
                'created_by' => $wf->created_by,
                'created_at' => $wf->created_at?->toISOString(),
            ];
        });

        return Response::json([
            'ok' => true,
            'summary' => [
                'total' => WorkspaceWorkflow::count(),
                'active' => WorkspaceWorkflow::where('status', 'active')->count(),
                'completed' => WorkspaceWorkflow::where('status', 'completed')->count(),
            ],
            'workflows' => $workflows,
        ]);
    }
}
