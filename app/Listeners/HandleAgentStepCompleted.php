<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Support\Str;
use Throwable;

class HandleAgentStepCompleted
{
    public function __construct(
        private WorkflowStateMachine $stateMachine,
        private P2pAgentService $agentService,
        private P2pTaskHandoverService $handoverService,
        private P2pService $p2p,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $payload = $event->payload;
        if (($payload['type'] ?? null) !== 'mailbox'
            || ($payload['app'] ?? null) !== 'dagent'
            || ($payload['msg_type'] ?? null) !== 'task_step_completed') {
            return;
        }

        $data = json_decode((string) ($payload['payload'] ?? ''), true);
        if (! is_array($data)) {
            return;
        }

        $workflowUuid = (string) ($data['workflow_uuid'] ?? '');
        $handoverId = (string) ($data['handover_id'] ?? '');
        $result = (array) ($data['result'] ?? []);

        if ($workflowUuid === '') {
            return;
        }

        $workflow = WorkspaceWorkflow::where('uuid', $workflowUuid)->first();
        if (! $workflow || ! $workflow->isActive()) {
            return;
        }

        // Tandai task lokal pengirim yang mendispatch handover ini
        if ($handoverId !== '') {
            $parentTask = WorkspaceTask::where('metadata->p2p_delegated->handover_id', $handoverId)->first();
            if ($parentTask) {
                $meta = $parentTask->metadata ?? [];
                $meta['p2p_delegated']['status'] = 'completed';
                $meta['p2p_delegated']['completed_at'] = $data['completed_at'] ?? now()->toISOString();
                $meta['p2p_delegated']['result'] = $result;
                $parentTask->metadata = $meta;
                $parentTask->status = 'done';
                $parentTask->completed_at = now();
                $parentTask->save();
            }
        }

        // Sinkronisasi artefak yang dilampirkan pada hasil penyelesaian langkah
        $sender = (string) ($payload['sender'] ?? '');
        $artifacts = (array) ($result['artifacts'] ?? []);
        if (! empty($artifacts) && $sender !== '') {
            $curStep = $workflow->currentStep();
            $stepId = $curStep['step_id'] ?? null;
            $stepRole = $curStep['role'] ?? 'Agent';

            foreach ($artifacts as $art) {
                if (! is_array($art)) {
                    continue;
                }
                $hash = (string) ($art['hash'] ?? '');
                if (! preg_match('/^[0-9a-f]{64}$/', $hash)) {
                    continue;
                }

                if (! $this->p2p->blobHas($hash)) {
                    try {
                        $this->p2p->blobPull($sender, $hash);
                    } catch (Throwable) {
                        // Lanjutkan jika penarikan gagal
                    }
                }

                $this->p2p->blobPin($hash, true);
                WorkspaceWorkflowArtifact::firstOrCreate(
                    ['uuid' => $art['uuid'] ?? (string) Str::uuid()],
                    [
                        'workflow_id' => $workflow->id,
                        'workflow_step_id' => $stepId,
                        'name' => (string) ($art['name'] ?? 'step-artifact'),
                        'hash' => $hash,
                        'mime_type' => (string) ($art['mime_type'] ?? 'application/octet-stream'),
                        'size_bytes' => (int) ($art['size_bytes'] ?? 0),
                        'creator_type' => 'agent',
                        'creator_name' => (string) ($art['creator_name'] ?? $stepRole),
                    ]
                );
            }
        }

        // Jalankan state machine untuk memajukan langkah
        $this->stateMachine->advanceStep($workflow, $result);

        // Auto-advance: delegasikan langkah selanjutnya jika alur kerja masih aktif
        if ($workflow->isActive()) {
            $nextStep = $workflow->currentStep();
            if (! $nextStep) {
                return;
            }

            $targetRole = (string) ($nextStep['role'] ?? 'general');
            $peer = $this->findMatchingPeerAgent($targetRole);

            if ($peer) {
                try {
                    $this->handoverService->delegateWorkflowStep($workflow, $peer['endpoint_id'], $nextStep['instructions'] ?? null);
                } catch (Throwable) {
                    // Fallback ke task lokal jika delegasi gagal
                    $this->createLocalTaskForStep($workflow, $nextStep);
                }
            } else {
                $this->createLocalTaskForStep($workflow, $nextStep);
            }
        }
    }

    private function findMatchingPeerAgent(string $role): ?array
    {
        $peers = $this->agentService->listPeerAgents();
        foreach ($peers as $p) {
            if (($p['role'] ?? '') === $role && ($p['online'] ?? false)) {
                return $p;
            }
        }

        // Jika tidak ada yang persis sama, pilih peer online pertama yang terpercaya
        foreach ($peers as $p) {
            if (($p['online'] ?? false) && ($p['trusted'] ?? false)) {
                return $p;
            }
        }

        return null;
    }

    private function createLocalTaskForStep(WorkspaceWorkflow $workflow, array $step): WorkspaceTask
    {
        $task = WorkspaceTask::create([
            'workflow_id' => $workflow->id,
            'workflow_step_id' => $step['step_id'],
            'title' => "[Step {$workflow->current_step_index}/{$workflow->totalSteps()}: {$step['role']}] {$step['title']}",
            'description' => $step['instructions'] ?? $workflow->description,
            'status' => 'todo',
            'priority' => 'high',
            'tags' => ['workflow', $step['role']],
        ]);

        $steps = $workflow->steps ?? [];
        if (isset($steps[$workflow->current_step_index])) {
            $steps[$workflow->current_step_index]['task_id'] = $task->id;
            $workflow->steps = $steps;
            $workflow->save();
        }

        return $task;
    }
}
