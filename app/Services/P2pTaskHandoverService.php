<?php

namespace App\Services;

use App\AgentMesh\Policy\Defaults;
use App\AgentMesh\Policy\PeerSendRefused;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Support\Str;
use InvalidArgumentException;

class P2pTaskHandoverService
{
    public function __construct(
        private P2pService $p2p,
        private P2pAgentService $agent,
    ) {}

    /**
     * Every handover send carries text the assistant may have written from member data, so an MCP call from a
     * marked conversation (or one without a known session) is refused here, whichever tool led to it.
     *
     * @throws PeerSendRefused
     */
    public static function refuseFromMarkedAssistant(): void
    {
        if (app()->bound('request') && request()->is('mcp/*') && Defaults::taint()->tainted()) {
            throw new PeerSendRefused('This chat already contains data from other people, so it cannot send work to peers. The owner can delegate from the task list, or start a new chat.');
        }
    }

    public function delegateTask(
        int $taskId,
        string $peerEndpointIdOrName,
        ?string $instructions = null,
        ?array $workflowMeta = null
    ): array {
        self::refuseFromMarkedAssistant();
        $task = WorkspaceTask::findOrFail($taskId);
        $resolved = $this->agent->resolveContact($peerEndpointIdOrName);
        $recipientId = $resolved['endpoint_id'] ?? $peerEndpointIdOrName;

        if (! preg_match('/^[0-9a-f]{64}$/', $recipientId)) {
            throw new InvalidArgumentException("Contact or endpoint_id '{$peerEndpointIdOrName}' is not valid.");
        }

        $self = $this->agent->selfEndpointId();
        if ($recipientId === $self) {
            throw new InvalidArgumentException('Cannot delegate a task to this node itself.');
        }

        $handoverId = (string) Str::uuid();
        $localProfile = $this->agent->getLocalProfile();

        $workflowPayload = $workflowMeta;
        if ($workflowPayload === null && $task->workflow_id) {
            $wf = $task->workflow;
            if ($wf) {
                $curStep = $wf->currentStep() ?? [];
                $workflowPayload = [
                    'workflow_uuid' => $wf->uuid,
                    'step_id' => $task->workflow_step_id ?? ($curStep['step_id'] ?? null),
                    'step_index' => $wf->current_step_index,
                    'total_steps' => $wf->totalSteps(),
                    'role' => $curStep['role'] ?? 'developer',
                ];
            }
        }

        $artifacts = WorkspaceWorkflowArtifact::query()
            ->where(function ($q) use ($task) {
                $q->where('task_id', $task->id);
                if ($task->workflow_id) {
                    $q->orWhere('workflow_id', $task->workflow_id);
                }
            })
            ->get();

        $artifactsPayload = $artifacts->map(fn ($a) => [
            'uuid' => $a->uuid,
            'name' => $a->name,
            'hash' => $a->hash,
            'mime_type' => $a->mime_type,
            'size_bytes' => $a->size_bytes,
            'workflow_step_id' => $a->workflow_step_id,
            'creator_type' => $a->creator_type,
            'creator_name' => $a->creator_name,
        ])->values()->all();

        $payload = [
            'handover_id' => $handoverId,
            'title' => $task->title,
            'description' => $task->description,
            'priority' => $task->priority,
            'due_date' => $task->due_date?->toDateString(),
            'tags' => $task->tags,
            'instructions' => $instructions,
            'workflow' => $workflowPayload,
            'artifacts' => $artifactsPayload,
            'origin' => [
                'endpoint_id' => $self,
                'agent_name' => $localProfile['name'] ?? 'DLabs AI Assistant',
                'agent_role' => $localProfile['role'] ?? 'general',
                'timestamp' => now()->toISOString(),
            ],
        ];

        // Proactively send the local blob to the peer
        foreach ($artifacts as $art) {
            $blobPath = $this->p2p->blobPath($art->hash);
            if (is_file($blobPath)) {
                try {
                    $this->p2p->blobSend($recipientId, $blobPath, $art->name, $art->mime_type);
                } catch (\Throwable) {
                    // Best-effort; the peer pulls via blobPull otherwise.
                }
            }
        }

        // Semantik dagent:task_handover memanfaatkan transport generic mailbox kernel.
        $this->p2p->mailboxSend($recipientId, 'dagent', 'task_handover', 'handover:'.$handoverId, $payload);

        $meta = $task->metadata ?? [];
        $meta['p2p_delegated'] = [
            'handover_id' => $handoverId,
            'recipient_endpoint_id' => $recipientId,
            'recipient_name' => $resolved['name'] ?? $resolved['local_name'] ?? $resolved['nickname'] ?? substr($recipientId, 0, 12),
            'instructions' => $instructions,
            'workflow' => $workflowPayload,
            'delegated_at' => now()->toISOString(),
            'status' => 'dispatched',
        ];
        $task->metadata = $meta;
        $task->save();

        if (app()->bound(WorkspaceActivityLogger::class)) {
            $recipName = $resolved['name'] ?? $resolved['local_name'] ?? substr($recipientId, 0, 12);
            app(WorkspaceActivityLogger::class)->logP2pHandover(
                action: 'dispatched',
                handoverId: $handoverId,
                sender: $self,
                receiver: $recipientId,
                summary: "Task '{$task->title}' delegated to {$recipName} via P2P.",
                details: ['task_id' => $task->id, 'instructions' => $instructions]
            );
        }

        return [
            'ok' => true,
            'handover_id' => $handoverId,
            'recipient_endpoint_id' => $recipientId,
            'task' => $task,
        ];
    }

    public function delegateWorkflowStep(
        WorkspaceWorkflow $workflow,
        string $peerEndpointIdOrName,
        ?string $instructions = null
    ): array {
        self::refuseFromMarkedAssistant();
        $curStep = $workflow->currentStep();
        if (! $curStep) {
            throw new InvalidArgumentException('Workflow has no active step to delegate.');
        }

        $resolved = $this->agent->resolveContact($peerEndpointIdOrName);
        $recipientId = $resolved['endpoint_id'] ?? $peerEndpointIdOrName;

        // Buat task lokal penampung status workflow sebelum delegasi
        $task = WorkspaceTask::create([
            'workflow_id' => $workflow->id,
            'workflow_step_id' => $curStep['step_id'],
            'title' => "[Step {$workflow->current_step_index}/{$workflow->totalSteps()}: {$curStep['role']}] {$curStep['title']}",
            'description' => $curStep['instructions'] ?? $workflow->description,
            'status' => 'in_progress',
            'priority' => 'high',
            'tags' => ['workflow', $curStep['role']],
        ]);

        $workflowMeta = [
            'workflow_uuid' => $workflow->uuid,
            'step_id' => $curStep['step_id'],
            'step_index' => $workflow->current_step_index,
            'total_steps' => $workflow->totalSteps(),
            'role' => $curStep['role'],
        ];

        $delegation = $this->delegateTask($task->id, $recipientId, $instructions ?? $curStep['instructions'], $workflowMeta);

        // Set the assignee on the workflow step
        $steps = $workflow->steps ?? [];
        if (isset($steps[$workflow->current_step_index])) {
            $steps[$workflow->current_step_index]['assignee_peer_id'] = $recipientId;
            $steps[$workflow->current_step_index]['task_id'] = $task->id;
            $workflow->steps = $steps;
            $workflow->save();
        }

        return $delegation;
    }

    public function notifyStepCompleted(int $taskId, array $result = []): ?array
    {
        self::refuseFromMarkedAssistant();
        $task = WorkspaceTask::findOrFail($taskId);
        $provenance = $task->metadata['p2p_provenance'] ?? null;
        if (! is_array($provenance)) {
            return null;
        }

        $sender = $provenance['origin_endpoint_id'] ?? null;
        $handoverId = $provenance['handover_id'] ?? null;
        $workflow = $provenance['workflow'] ?? null;

        if (! $sender || ! $handoverId || ! is_array($workflow)) {
            return null;
        }

        $payload = [
            'handover_id' => $handoverId,
            'workflow_uuid' => $workflow['workflow_uuid'] ?? '',
            'step_id' => $workflow['step_id'] ?? '',
            'step_index' => $workflow['step_index'] ?? 0,
            'role' => $workflow['role'] ?? 'unknown',
            'result' => $result,
            'completed_at' => now()->toISOString(),
        ];

        $this->p2p->mailboxSend($sender, 'dagent', 'task_step_completed', 'step_done:'.$handoverId, $payload);

        $meta = $task->metadata ?? [];
        $meta['p2p_provenance']['step_completed_notified_at'] = now()->toISOString();
        $task->metadata = $meta;
        $task->save();

        if (app()->bound(WorkspaceActivityLogger::class)) {
            $recipName = $resolved['name'] ?? $resolved['local_name'] ?? substr($recipientId, 0, 12);
            app(WorkspaceActivityLogger::class)->logP2pHandover(
                action: 'dispatched',
                handoverId: $handoverId,
                sender: $self,
                receiver: $recipientId,
                summary: "Task '{$task->title}' delegated to {$recipName} via P2P.",
                details: ['task_id' => $task->id, 'instructions' => $instructions]
            );
        }

        return [
            'ok' => true,
            'notified_endpoint' => $sender,
            'payload' => $payload,
        ];
    }
}
