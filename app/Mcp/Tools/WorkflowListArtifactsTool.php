<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class WorkflowListArtifactsTool extends Tool
{
    protected string $name = 'workflow.list_artifacts';

    protected string $description = 'Melihat daftar seluruh berkas artefak yang telah dilampirkan pada suatu alur kerja multi-agen.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID alur kerja yang ingin diperiksa artefaknya (wajib)'),
        ];
    }

    public function handle(Request $request): Response
    {
        $uuid = trim((string) $request->get('workflow_uuid'));
        if ($uuid === '') {
            return Response::error('Field "workflow_uuid" wajib diisi.');
        }

        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return Response::error("Alur kerja dengan UUID '{$uuid}' tidak ditemukan.");
        }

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
