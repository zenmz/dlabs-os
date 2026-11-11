<?php

namespace App\Services;

use App\Models\WorkspaceTask;
use Illuminate\Support\Str;
use InvalidArgumentException;

class P2pTaskHandoverService
{
    public function __construct(
        private P2pService $p2p,
        private P2pAgentService $agent,
    ) {}

    public function delegateTask(int $taskId, string $peerEndpointIdOrName, ?string $instructions = null): array
    {
        $task = WorkspaceTask::findOrFail($taskId);
        $resolved = $this->agent->resolveContact($peerEndpointIdOrName);
        $recipientId = $resolved['endpoint_id'] ?? $peerEndpointIdOrName;

        if (! preg_match('/^[0-9a-f]{64}$/', $recipientId)) {
            throw new InvalidArgumentException("Kontak atau endpoint_id '{$peerEndpointIdOrName}' tidak valid.");
        }

        $self = $this->agent->selfEndpointId();
        if ($recipientId === $self) {
            throw new InvalidArgumentException('Tidak dapat mendelegasikan tugas ke node sendiri.');
        }

        $handoverId = (string) Str::uuid();
        $localProfile = $this->agent->getLocalProfile();

        $payload = [
            'handover_id' => $handoverId,
            'title' => $task->title,
            'description' => $task->description,
            'priority' => $task->priority,
            'due_date' => $task->due_date?->toDateString(),
            'tags' => $task->tags,
            'instructions' => $instructions,
            'origin' => [
                'endpoint_id' => $self,
                'agent_name' => $localProfile['name'] ?? 'DLabs AI Assistant',
                'agent_role' => $localProfile['role'] ?? 'general',
                'timestamp' => now()->toISOString(),
            ],
        ];

        // Semantik dagent:task_handover memanfaatkan transport generic mailbox kernel.
        $this->p2p->mailboxSend($recipientId, 'dagent', 'task_handover', 'handover:'.$handoverId, $payload);

        $meta = $task->metadata ?? [];
        $meta['p2p_delegated'] = [
            'handover_id' => $handoverId,
            'recipient_endpoint_id' => $recipientId,
            'recipient_name' => $resolved['name'] ?? $resolved['local_name'] ?? $resolved['nickname'] ?? substr($recipientId, 0, 12),
            'instructions' => $instructions,
            'delegated_at' => now()->toISOString(),
            'status' => 'dispatched',
        ];
        $task->metadata = $meta;
        $task->save();

        return [
            'ok' => true,
            'handover_id' => $handoverId,
            'recipient_endpoint_id' => $recipientId,
            'task' => $task,
        ];
    }
}
