<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Answering\PeerProvenance;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

#[IsReadOnly]
class WorkflowListArtifactsTool extends Tool
{
    protected string $name = 'workflow.list_artifacts';

    protected string $description = 'Lists all artifact files attached to a multi-agent workflow.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID of the workflow whose artifacts to list (required)'),
        ];
    }

    public function handle(Request $request): Response
    {
        $uuid = trim((string) $request->get('workflow_uuid'));
        if ($uuid === '') {
            return Response::error('Field "workflow_uuid" is required.');
        }

        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return Response::error("Workflow with UUID '{$uuid}' not found.");
        }

        PeerProvenance::markIfCarried([$workflow]);
        $artifacts = $workflow->artifacts()->latest()->get()->map(function (WorkspaceWorkflowArtifact $art) {
            return [
                'uuid' => $art->uuid,
                'name' => $art->name,
                'hash' => $art->hash,
                'mime_type' => $art->mime_type,
                'size_bytes' => $art->size_bytes,
                'formatted_size' => $art->formattedSize(),
                'workflow_step_id' => $art->workflow_step_id,
                'creator_type' => $art->creator_type,
                'creator_name' => $art->creator_name,
                'is_textual' => $art->isTextual(),
                'created_at' => $art->created_at?->toISOString(),
            ];
        });

        return Response::json([
            'ok' => true,
            'workflow_uuid' => $uuid,
            'total_artifacts' => count($artifacts),
            'artifacts' => $artifacts,
        ]);
    }
}
