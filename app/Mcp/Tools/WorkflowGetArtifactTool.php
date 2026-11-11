<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceWorkflowArtifact;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class WorkflowGetArtifactTool extends Tool
{
    protected string $name = 'workflow.get_artifact';

    protected string $description = 'Membaca konten dan metadata berkas artefak (spesifikasi .md, OpenAPI schema, diff patch, atau log) yang dilampirkan oleh agen sebelumnya.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'artifact_uuid' => $schema->string()->description('UUID atau hash SHA-256 berkas artefak yang ingin dibaca (wajib)'),
            'max_chars' => $schema->integer()->description('Batas maksimal karakter konten yang dikembalikan (default: 20000)'),
        ];
    }

    public function handle(Request $request, WorkflowArtifactService $artifactService): Response
    {
        $id = trim((string) $request->get('artifact_uuid'));
        if ($id === '') {
            return Response::error('Field "artifact_uuid" wajib diisi.');
        }

        $artifact = WorkspaceWorkflowArtifact::where('uuid', $id)
            ->orWhere('hash', $id)
            ->first();

        if (! $artifact) {
            return Response::error("Artefak dengan pengenal '{$id}' tidak ditemukan.");
        }

        $maxChars = (int) ($request->get('max_chars') ?: 20000);
        $preview = $artifactService->previewArtifact($artifact, $maxChars);

        return Response::json([
            'ok' => true,
            'artifact' => $preview,
        ]);
    }
}
