<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Services\P2pService;
use Throwable;

class HandleAgentTaskHandover
{
    public function __construct(
        private P2pService $p2p,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $payload = $event->payload;
        if (($payload['type'] ?? null) !== 'mailbox'
            || ($payload['app'] ?? null) !== 'dagent'
            || ($payload['msg_type'] ?? null) !== 'task_handover') {
            return;
        }

        $data = json_decode((string) ($payload['payload'] ?? ''), true);
        if (! is_array($data)) {
            return;
        }

        $sender = (string) ($payload['sender'] ?? '');
        $handoverId = (string) ($data['handover_id'] ?? '');
        if ($sender === '' || $handoverId === '') {
            return;
        }

        if (! $this->p2p->isKnownContact($sender)) {
            return;
        }

        // Idempotensi at-least-once: kirim ulang ACK bila handover sudah tersimpan sebelumnya.
        $existing = WorkspaceTask::where('metadata->p2p_provenance->handover_id', $handoverId)->first();
        if ($existing) {
            $this->sendAck($sender, $handoverId, $existing->id);

            return;
        }

        $origin = (array) ($data['origin'] ?? []);
        $agentName = (string) ($origin['agent_name'] ?? 'Peer Agent');
        $agentRole = (string) ($origin['agent_role'] ?? 'peer');
        $priority = in_array($data['priority'] ?? '', ['low', 'medium', 'high', 'urgent'], true)
            ? $data['priority']
            : 'medium';

        $tags = array_values(array_unique(array_merge((array) ($data['tags'] ?? []), ['p2p', 'handover'])));
        $workflowMeta = isset($data['workflow']) && is_array($data['workflow']) ? $data['workflow'] : null;
        if ($workflowMeta) {
            $tags[] = 'workflow';
            if (! empty($workflowMeta['role'])) {
                $tags[] = (string) $workflowMeta['role'];
            }
        }
        $tags = array_values(array_unique($tags));

        $provenance = [
            'handover_id' => $handoverId,
            'origin_endpoint_id' => $sender,
            'origin_agent_name' => $agentName,
            'origin_agent_role' => $agentRole,
            'delegated_at' => $origin['timestamp'] ?? now()->toISOString(),
            'instructions' => (string) ($data['instructions'] ?? ''),
            'workflow' => $workflowMeta,
        ];

        $titlePrefix = $workflowMeta && ! empty($workflowMeta['role'])
            ? "[Handover: {$workflowMeta['role']}] "
            : '[Handover] ';

        $task = WorkspaceTask::create([
            'title' => $titlePrefix.trim((string) ($data['title'] ?? 'Untitled Task')),
            'description' => $data['description'] ?? null,
            'status' => 'todo',
            'priority' => $priority,
            'due_date' => $data['due_date'] ?? null,
            'tags' => $tags,
            'metadata' => [
                'p2p_provenance' => $provenance,
            ],
        ]);

        $this->sendAck($sender, $handoverId, $task->id);
    }

    private function sendAck(string $sender, string $handoverId, int $taskId): void
    {
        try {
            $this->p2p->mailboxSend($sender, 'dagent', 'task_handover_ack', 'ack:'.$handoverId, [
                'handover_id' => $handoverId,
                'received_task_id' => $taskId,
                'received_at' => now()->toISOString(),
            ]);
        } catch (Throwable) {
            // Pengirim mungkin telah offline; non-fatal.
        }
    }
}
