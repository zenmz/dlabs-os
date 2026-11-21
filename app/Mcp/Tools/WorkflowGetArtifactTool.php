<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Answering\PeerProvenance;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

#[IsReadOnly]
class WorkflowGetArtifactTool extends Tool
{
    protected string $name = 'workflow.get_artifact';

    protected string $description = 'Reads the content and metadata of an artifact file (.md spec, OpenAPI schema, diff patch, or log) attached by a previous agent.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'artifact_uuid' => $schema->string()->description('UUID or SHA-256 hash of the artifact file to read (required)'),
            'max_chars' => $schema->integer()->description('Maximum number of content characters returned (default: 20000)'),
        ];
    }

    public function handle(Request $request, WorkflowArtifactService $artifactService): Response
    {
        $id = trim((string) $request->get('artifact_uuid'));
        if ($id === '') {
            return Response::error('Field "artifact_uuid" is required.');
        }

        $artifact = WorkspaceWorkflowArtifact::where('uuid', $id)
            ->orWhere('hash', $id)
            ->first();

        if (! $artifact) {
            return Response::error("Artifact with identifier '{$id}' not found.");
        }

        PeerProvenance::markIfCarried([WorkspaceWorkflow::find($artifact->workflow_id)]);
        $maxChars = (int) ($request->get('max_chars') ?: 20000);
        $preview = $artifactService->previewArtifact($artifact, $maxChars);

        return Response::json([
            'ok' => true,
            'artifact' => $preview,
        ]);
    }
}
