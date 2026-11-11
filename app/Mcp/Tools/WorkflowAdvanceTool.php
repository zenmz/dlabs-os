<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Services\P2pAgentService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class WorkflowAdvanceTool extends Tool
{
    protected string $name = 'workflow.advance';

    protected string $description = 'Menyelesaikan langkah aktif pada alur kerja, mencatat output artefak, dan memajukan alur kerja ke agen peran berikutnya.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID alur kerja yang ingin dimajukan (wajib)'),
            'summary' => $schema->string()->description('Ringkasan hasil kerja tahapan saat ini (wajib)'),
            'artifacts' => $schema->array()->description('Daftar tautan, dokumen, atau file hasil kerja (opsional)'),
        ];
    }

    public function handle(
        Request $request,
        WorkflowStateMachine $stateMachine,
        P2pAgentService $agentService,
        P2pTaskHandoverService $handoverService
    ): Response {
        $uuid = (string) $request->get('workflow_uuid');
        $summary = trim((string) $request->get('summary'));

        if ($uuid === '') {
            return Response::error('Field "workflow_uuid" wajib diisi.');
        }

        if ($summary === '') {
            return Response::error('Field "summary" hasil pekerjaan wajib diisi.');
        }

        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return Response::error("Alur kerja dengan UUID '{$uuid}' tidak ditemukan.");
        }

        if (! $workflow->isActive()) {
            return Response::error("Alur kerja tidak dalam status aktif (status: {$workflow->status}).");
        }

        try {
            $curStep = $workflow->currentStep();
            $stepResult = [
                'summary' => $summary,
                'artifacts' => is_array($request->get('artifacts')) ? $request->get('artifacts') : [],
            ];

            // Tandai task lokal jika ada
            if ($curStep && ! empty($curStep['task_id'])) {
                $task = WorkspaceTask::find($curStep['task_id']);
                if ($task) {
                    $task->status = 'done';
                    $task->completed_at = now();
                    $task->save();
                }
            }

            $stateMachine->advanceStep($workflow, $stepResult);

            $delegationStatus = 'workflow_completed';
            if ($workflow->isActive()) {
                $nextStep = $workflow->currentStep();
                $targetRole = (string) ($nextStep['role'] ?? 'general');

                // Cari peer agent online dengan role tersebut
                $peer = null;
                $peers = $agentService->listPeerAgents();
                foreach ($peers as $p) {
                    if (($p['role'] ?? '') === $targetRole && ($p['online'] ?? false)) {
                        $peer = $p;
                        break;
                    }
                }

                if ($peer) {
                    try {
                        $handoverService->delegateWorkflowStep($workflow, $peer['endpoint_id'], $nextStep['instructions'] ?? null);
                        $delegationStatus = "delegated_to_peer:{$peer['name']}";
                    } catch (Throwable) {
                        $delegationStatus = 'fallback_local_task';
                    }
                } else {
                    $delegationStatus = 'assigned_to_local_task';
                }
            }

            return Response::json([
                'ok' => true,
                'message' => "Langkah selesai. Status alur kerja: {$workflow->status}",
                'workflow' => [
                    'uuid' => $workflow->uuid,
                    'status' => $workflow->status,
                    'current_step_index' => $workflow->current_step_index,
                    'total_steps' => $workflow->totalSteps(),
                    'delegation' => $delegationStatus,
                ],
            ]);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
