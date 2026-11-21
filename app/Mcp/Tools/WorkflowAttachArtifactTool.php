<?php

namespace App\Mcp\Tools;

use App\Mcp\Attributes\AllowedWithPeerData;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

#[AllowedWithPeerData]
class WorkflowAttachArtifactTool extends Tool
{
    protected string $name = 'workflow.attach_artifact';

    protected string $description = 'Saves and attaches an artifact file (.md spec, OpenAPI JSON, git diff patch, or log) to the active workflow.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID of the workflow to attach the artifact to (required)'),
            'name' => $schema->string()->description('Artifact file name, e.g. "architecture-spec.md" or "patch.diff" (required)'),
            'content' => $schema->string()->description('File content as text, JSON, Markdown, or diff (required)'),
            'mime_type' => $schema->string()->description('Optional file MIME type, e.g. "text/markdown" or "application/json"'),
            'step_id' => $schema->string()->description('Optional workflow step ID (default: current active step)'),
            'task_id' => $schema->integer()->description('Optional local task ID to link'),
            'creator_name' => $schema->string()->description('Name of the agent that created the artifact (default: "AI Assistant")'),
        ];
    }

    public function handle(Request $request, WorkflowArtifactService $artifactService): Response
    {
        $uuid = (string) $request->get('workflow_uuid');
        $name = trim((string) $request->get('name'));
        $content = (string) $request->get('content');

        if ($uuid === '') {
            return Response::error('Field "workflow_uuid" is required.');
        }

        if ($name === '') {
            return Response::error('Field "name" (file name) is required.');
        }

        if ($content === '') {
            return Response::error('Field "content" (file content) is required.');
        }

        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return Response::error("Workflow with UUID '{$uuid}' not found.");
        }

        $taskId = $request->get('task_id');
        $task = $taskId ? WorkspaceTask::find($taskId) : null;
        $stepId = $request->get('step_id') ?: ($workflow->currentStep()['step_id'] ?? null);

        $artifact = $artifactService->storeContent(
            name: $name,
            content: $content,
            workflow: $workflow,
            stepId: $stepId,
            task: $task,
            creatorType: 'agent',
            creatorName: $request->get('creator_name') ?: 'AI Assistant',
            mimeType: $request->get('mime_type')
        );

        return Response::json([
            'ok' => true,
            'message' => "Artifact '{$name}' saved and attached to the workflow.",
            'artifact' => [
                'uuid' => $artifact->uuid,
                'name' => $artifact->name,
                'hash' => $artifact->hash,
                'mime_type' => $artifact->mime_type,
                'size_bytes' => $artifact->size_bytes,
                'formatted_size' => $artifact->formattedSize(),
                'workflow_step_id' => $artifact->workflow_step_id,
                'creator_name' => $artifact->creator_name,
            ],
        ]);
    }
}
