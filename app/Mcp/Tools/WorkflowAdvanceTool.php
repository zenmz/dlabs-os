<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Policy\PeerSendRefused;
use App\Mcp\Attributes\AllowedWithPeerData;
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

#[AllowedWithPeerData]
class WorkflowAdvanceTool extends Tool
{
    protected string $name = 'workflow.advance';

    protected string $description = 'Completes the active workflow step, records artifact output, and advances the workflow to the next role\'s agent.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'workflow_uuid' => $schema->string()->description('UUID of the workflow to advance (required)'),
            'summary' => $schema->string()->description('Summary of the current step\'s results (required)'),
            'artifacts' => $schema->array()->description('List of links, documents, or files produced (optional)'),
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
            return Response::error('Field "workflow_uuid" is required.');
        }

        if ($summary === '') {
            return Response::error('Field "summary" (work result) is required.');
        }

        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return Response::error("Workflow with UUID '{$uuid}' not found.");
        }

        if (! $workflow->isActive()) {
            return Response::error("Workflow is not active (status: {$workflow->status}).");
        }

        try {
            $curStep = $workflow->currentStep();
            $stepResult = [
                'summary' => $summary,
                'artifacts' => is_array($request->get('artifacts')) ? $request->get('artifacts') : [],
            ];

            // Mark the local task if present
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

                // Find an online peer agent with that role
                $peer = null;
                try {
                    $peers = $agentService->listPeerAgents();
                } catch (Throwable) {
                    // the step is already advanced; with p2pd down it simply stays local
                    $peers = [];
                }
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
                    } catch (PeerSendRefused $e) {
                        $delegationStatus = 'assigned_to_local_task';
                        $delegationNote = $e->getMessage();
                    } catch (Throwable) {
                        $delegationStatus = 'fallback_local_task';
                    }
                } else {
                    $delegationStatus = 'assigned_to_local_task';
                }
            }

            return Response::json([
                'ok' => true,
                'message' => "Step completed. Workflow status: {$workflow->status}",
                'workflow' => [
                    'uuid' => $workflow->uuid,
                    'status' => $workflow->status,
                    'current_step_index' => $workflow->current_step_index,
                    'total_steps' => $workflow->totalSteps(),
                    'delegation' => $delegationStatus,
                ],
            ] + (isset($delegationNote) ? ['delegation_note' => $delegationNote] : []));
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
