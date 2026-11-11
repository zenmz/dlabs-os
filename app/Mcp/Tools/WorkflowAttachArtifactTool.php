<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class WorkflowAttachArtifactTool extends Tool
{
    protected string $name = 'workflow.attach_artifact';

    protected string $description = 'Menyimpan dan melampirkan berkas artefak (spesifikasi .md, OpenAPI JSON, diff patch kode git, atau log) ke alur kerja aktif.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID alur kerja yang ingin dilampirkan artefak (wajib)'),
            'name' => $schema->string()->description('Nama berkas artefak, mis. "architecture-spec.md" atau "patch.diff" (wajib)'),
            'content' => $schema->string()->description('Isi konten teks, JSON, Markdown, atau Diff berkas (wajib)'),
            'mime_type' => $schema->string()->description('Tipe MIME berkas opsional, mis. "text/markdown" atau "application/json"'),
            'step_id' => $schema->string()->description('ID tahapan alur kerja opsional (default: tahapan aktif saat ini)'),
            'task_id' => $schema->integer()->description('ID tugas lokal opsional untuk ditautkan'),
            'creator_name' => $schema->string()->description('Nama identitas agen pembuat artefak (default: "AI Assistant")'),
        ];
    }

    public function handle(Request $request, WorkflowArtifactService $artifactService): Response
    {
        $uuid = (string) $request->get('workflow_uuid');
        $name = trim((string) $request->get('name'));
        $content = (string) $request->get('content');

        if ($uuid === '') {
            return Response::error('Field "workflow_uuid" wajib diisi.');
        }

        if ($name === '') {
            return Response::error('Field "name" (nama berkas) wajib diisi.');
        }

        if ($content === '') {
            return Response::error('Field "content" (konten berkas) wajib diisi.');
        }

        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return Response::error("Alur kerja dengan UUID '{$uuid}' tidak ditemukan.");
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
            'message' => "Artefak '{$name}' berhasil disimpan dan dilampirkan ke alur kerja.",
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
