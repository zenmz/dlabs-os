<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\WorkspaceWorkflow;
use App\Services\P2pAgentService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Throwable;

class WorkflowController extends Controller
{
    public function __construct(
        private WorkflowStateMachine $stateMachine,
        private P2pAgentService $agentService,
        private P2pTaskHandoverService $handoverService,
    ) {}

    public function index(Request $request): JsonResponse
    {
        $query = WorkspaceWorkflow::query()->latest();

        $status = $request->query('status');
        if ($status && in_array($status, ['active', 'completed', 'paused', 'failed'], true)) {
            $query->where('status', $status);
        }

        $workflows = $query->limit(50)->get()->map(function (WorkspaceWorkflow $wf) {
            return [
                'id' => $wf->id,
                'uuid' => $wf->uuid,
                'title' => $wf->title,
                'description' => $wf->description,
                'status' => $wf->status,
                'current_step_index' => $wf->current_step_index,
                'total_steps' => $wf->totalSteps(),
                'current_step' => $wf->currentStep(),
                'created_by' => $wf->created_by,
                'completed_at' => $wf->completed_at?->toISOString(),
                'created_at' => $wf->created_at?->toISOString(),
            ];
        });

        return response()->json([
            'ok' => true,
            'summary' => [
                'total' => WorkspaceWorkflow::count(),
                'active' => WorkspaceWorkflow::where('status', 'active')->count(),
                'completed' => WorkspaceWorkflow::where('status', 'completed')->count(),
            ],
            'workflows' => $workflows,
        ]);
    }

    public function show(string $uuid): JsonResponse
    {
        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->with('tasks')->first();
        if (! $workflow) {
            return response()->json(['ok' => false, 'error' => 'Workflow not found.'], 404);
        }

        return response()->json([
            'ok' => true,
            'workflow' => [
                'id' => $workflow->id,
                'uuid' => $workflow->uuid,
                'title' => $workflow->title,
                'description' => $workflow->description,
                'status' => $workflow->status,
                'current_step_index' => $workflow->current_step_index,
                'total_steps' => $workflow->totalSteps(),
                'steps' => $workflow->steps,
                'context' => $workflow->context,
                'created_by' => $workflow->created_by,
                'tasks' => $workflow->tasks,
                'completed_at' => $workflow->completed_at?->toISOString(),
                'created_at' => $workflow->created_at?->toISOString(),
            ],
        ]);
    }

    public function store(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'title' => ['required', 'string', 'max:255'],
            'description' => ['nullable', 'string'],
            'initial_context' => ['nullable', 'array'],
        ]);

        $workflow = $this->stateMachine->createWorkflow(
            title: $validated['title'],
            description: $validated['description'] ?? null,
            steps: [],
            initialContext: $validated['initial_context'] ?? [],
            createdBy: 'Desktop User'
        );

        return response()->json([
            'ok' => true,
            'workflow' => $workflow,
        ], 201);
    }

    public function advance(Request $request, string $uuid): JsonResponse
    {
        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return response()->json(['ok' => false, 'error' => 'Workflow not found.'], 404);
        }

        $validated = $request->validate([
            'summary' => ['required', 'string'],
            'artifacts' => ['nullable', 'array'],
        ]);

        try {
            $stepResult = [
                'summary' => $validated['summary'],
                'artifacts' => $validated['artifacts'] ?? [],
            ];

            $this->stateMachine->advanceStep($workflow, $stepResult);

            if ($workflow->isActive()) {
                $nextStep = $workflow->currentStep();
                $targetRole = (string) ($nextStep['role'] ?? 'general');

                $peer = null;
                try {
                    $peers = $this->agentService->listPeerAgents();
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
                        $this->handoverService->delegateWorkflowStep($workflow, $peer['endpoint_id'], $nextStep['instructions'] ?? null);
                    } catch (Throwable) {
                        // Ignore remote delegation errors
                    }
                }
            }

            return response()->json([
                'ok' => true,
                'workflow' => $workflow->fresh(),
            ]);
        } catch (Throwable $e) {
            return response()->json(['ok' => false, 'error' => $e->getMessage()], 422);
        }
    }

    public function pause(string $uuid): JsonResponse
    {
        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return response()->json(['ok' => false, 'error' => 'Workflow not found.'], 404);
        }

        $this->stateMachine->pauseWorkflow($workflow);

        return response()->json(['ok' => true, 'workflow' => $workflow->fresh()]);
    }

    public function resume(string $uuid): JsonResponse
    {
        $workflow = WorkspaceWorkflow::where('uuid', $uuid)->first();
        if (! $workflow) {
            return response()->json(['ok' => false, 'error' => 'Workflow not found.'], 404);
        }

        $this->stateMachine->resumeWorkflow($workflow);

        return response()->json(['ok' => true, 'workflow' => $workflow->fresh()]);
    }
}
