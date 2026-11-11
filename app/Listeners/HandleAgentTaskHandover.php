<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pService;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Support\Str;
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

        $artifactsData = (array) ($data['artifacts'] ?? []);
        if (! empty($artifactsData)) {
            $this->syncInboundArtifacts($sender, $task, $artifactsData, $workflowMeta, $agentName);
        }

        if (app()->bound(WorkspaceActivityLogger::class)) {
            app(WorkspaceActivityLogger::class)->logP2pHandover(
                action: 'received',
                handoverId: $handoverId,
                sender: $sender,
                receiver: 'local',
                summary: "Tugas '{$task->title}' diterima dari {$agentName} via P2P.",
                details: ['task_id' => $task->id, 'sender_role' => $agentRole]
            );
        }

        $this->sendAck($sender, $handoverId, $task->id);
    }

    private function syncInboundArtifacts(string $sender, WorkspaceTask $task, array $artifactsData, ?array $workflowMeta, string $agentName): void
    {
        $workflowUuid = $workflowMeta['workflow_uuid'] ?? null;
        $localWorkflow = $workflowUuid ? WorkspaceWorkflow::where('uuid', $workflowUuid)->first() : null;

        foreach ($artifactsData as $art) {
            if (! is_array($art)) {
                continue;
            }

            $hash = (string) ($art['hash'] ?? '');
            if (! preg_match('/^[0-9a-f]{64}$/', $hash)) {
                continue;
            }

            // Jika blob belum ada di node lokal, tarik dari peer pengirim
            if (! $this->p2p->blobHas($hash)) {
                try {
                    $pulled = $this->p2p->blobPull($sender, $hash);
                    if (! $pulled) {
                        continue;
                    }
                } catch (Throwable) {
                    continue;
                }
            }

            // Sematkan blob agar tahan dari auto-pruning kernel
            $this->p2p->blobPin($hash, true);

            // Catat di database lokal jika belum ada
            WorkspaceWorkflowArtifact::firstOrCreate(
                ['uuid' => $art['uuid'] ?? (string) Str::uuid()],
                [
                    'workflow_id' => $localWorkflow?->id,
                    'workflow_step_id' => $art['workflow_step_id'] ?? ($workflowMeta['step_id'] ?? null),
                    'task_id' => $task->id,
                    'name' => (string) ($art['name'] ?? 'artifact'),
                    'hash' => $hash,
                    'mime_type' => (string) ($art['mime_type'] ?? 'application/octet-stream'),
                    'size_bytes' => (int) ($art['size_bytes'] ?? 0),
                    'creator_type' => (string) ($art['creator_type'] ?? 'agent'),
                    'creator_name' => (string) ($art['creator_name'] ?? $agentName),
                ]
            );
        }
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
