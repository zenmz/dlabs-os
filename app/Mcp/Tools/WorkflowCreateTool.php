<?php

namespace App\Mcp\Tools;

use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class WorkflowCreateTool extends Tool
{
    protected string $name = 'workflow.create';

    protected string $description = 'Membuat alur kerja multi-agen baru dengan pipeline tahapan berantai (default: architect -> backend -> frontend -> qa).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'title' => $schema->string()->description('Judul atau nama proyek/alur kerja (wajib)'),
            'description' => $schema->string()->description('Ringkasan tujuan alur kerja'),
            'initial_context' => $schema->object()->description('Data konteks awal alur kerja (misal nama repo, issue id, dokumen rujukan)'),
        ];
    }

    public function handle(Request $request, WorkflowStateMachine $stateMachine): Response
    {
        $title = trim((string) $request->get('title'));
        if ($title === '') {
            return Response::error('Field "title" wajib diisi.');
        }

        try {
            $context = is_array($request->get('initial_context')) ? $request->get('initial_context') : [];
            $workflow = $stateMachine->createWorkflow(
                title: $title,
                description: $request->get('description'),
                steps: [],
                initialContext: $context,
                createdBy: 'AI Agent'
            );

            return Response::json([
                'ok' => true,
                'message' => "Alur kerja '{$workflow->title}' berhasil dibuat.",
                'workflow' => [
                    'id' => $workflow->id,
                    'uuid' => $workflow->uuid,
                    'title' => $workflow->title,
                    'status' => $workflow->status,
                    'current_step' => $workflow->currentStep(),
                    'total_steps' => $workflow->totalSteps(),
                ],
            ]);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
