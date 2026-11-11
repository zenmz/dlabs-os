<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\BinaryFileResponse;

class WorkflowArtifactController extends Controller
{
    public function __construct(
        private WorkflowArtifactService $artifactService,
    ) {}

    public function index(string $uuid): JsonResponse
    {
        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return response()->json(['ok' => false, 'error' => 'Alur kerja tidak ditemukan.'], 404);
        }

        $artifacts = $workflow->artifacts()->latest()->get()->map(function (WorkspaceWorkflowArtifact $art) {
            return [
                'id' => $art->id,
                'uuid' => $art->uuid,
                'name' => $art->name,
                'hash' => $art->hash,
                'mime_type' => $art->mime_type,
                'size_bytes' => $art->size_bytes,
                'formatted_size' => $art->formattedSize(),
                'workflow_step_id' => $art->workflow_step_id,
                'task_id' => $art->task_id,
                'creator_type' => $art->creator_type,
                'creator_name' => $art->creator_name,
                'is_textual' => $art->isTextual(),
                'is_diff' => $art->isDiff(),
                'is_markdown' => $art->isMarkdown(),
                'is_json' => $art->isJson(),
                'is_image' => $art->isImage(),
                'metadata' => $art->metadata,
                'created_at' => $art->created_at?->toISOString(),
            ];
        });

        return response()->json([
            'ok' => true,
            'workflow_uuid' => $uuid,
            'artifacts' => $artifacts,
        ]);
    }

    public function store(Request $request, string $uuid): JsonResponse
    {
        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return response()->json(['ok' => false, 'error' => 'Alur kerja tidak ditemukan.'], 404);
        }

        $taskId = $request->input('task_id');
        $task = $taskId ? WorkspaceTask::find($taskId) : null;
        $stepId = $request->input('step_id') ?: ($workflow->currentStep()['step_id'] ?? null);

        if ($request->hasFile('file')) {
            $request->validate([
                'file' => ['required', 'file', 'max:65536'], // maks 64MB sesuai MAX_BLOB daemon
                'step_id' => ['nullable', 'string', 'max:64'],
                'creator_name' => ['nullable', 'string', 'max:100'],
            ]);

            $artifact = $this->artifactService->storeUploadedFile(
                file: $request->file('file'),
                workflow: $workflow,
                stepId: $stepId,
                task: $task,
                creatorType: 'user',
                creatorName: $request->input('creator_name') ?: 'Desktop User'
            );
        } else {
            $validated = $request->validate([
                'name' => ['required', 'string', 'max:255'],
                'content' => ['required', 'string'],
                'mime_type' => ['nullable', 'string', 'max:100'],
                'step_id' => ['nullable', 'string', 'max:64'],
                'creator_name' => ['nullable', 'string', 'max:100'],
                'metadata' => ['nullable', 'array'],
            ]);

            $artifact = $this->artifactService->storeContent(
                name: $validated['name'],
                content: $validated['content'],
                workflow: $workflow,
                stepId: $stepId,
                task: $task,
                creatorType: $request->input('creator_type', 'agent'),
                creatorName: $validated['creator_name'] ?? 'AI Assistant',
                mimeType: $validated['mime_type'] ?? null,
                metadata: $validated['metadata'] ?? []
            );
        }

        return response()->json([
            'ok' => true,
            'artifact' => [
                'id' => $artifact->id,
                'uuid' => $artifact->uuid,
                'name' => $artifact->name,
                'hash' => $artifact->hash,
                'mime_type' => $artifact->mime_type,
                'size_bytes' => $artifact->size_bytes,
                'formatted_size' => $artifact->formattedSize(),
                'workflow_step_id' => $artifact->workflow_step_id,
                'creator_type' => $artifact->creator_type,
                'creator_name' => $artifact->creator_name,
                'created_at' => $artifact->created_at?->toISOString(),
            ],
        ], 201);
    }

    public function download(string $uuid): BinaryFileResponse|JsonResponse
    {
        $artifact = WorkspaceWorkflowArtifact::where('uuid', $uuid)->first();
        if (! $artifact) {
            return response()->json(['ok' => false, 'error' => 'Artefak tidak ditemukan.'], 404);
        }

        $path = $this->artifactService->getBlobPath($artifact);
        if (! is_file($path)) {
            return response()->json(['ok' => false, 'error' => 'Berkas blob tidak ditemukan di penyimpanan lokal.'], 404);
        }

        return response()->download($path, $artifact->name, [
            'Content-Type' => $artifact->mime_type,
        ]);
    }

    public function preview(string $uuid): JsonResponse
    {
        $artifact = WorkspaceWorkflowArtifact::where('uuid', $uuid)->first();
        if (! $artifact) {
            return response()->json(['ok' => false, 'error' => 'Artefak tidak ditemukan.'], 404);
        }

        $preview = $this->artifactService->previewArtifact($artifact);

        return response()->json([
            'ok' => true,
            'preview' => $preview,
        ]);
    }
}
