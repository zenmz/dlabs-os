<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;

class HandleAgentTaskAck
{
    public function handle(P2pInboundEvent $event): void
    {
        $payload = $event->payload;
        if (($payload['type'] ?? null) !== 'mailbox'
            || ($payload['app'] ?? null) !== 'dagent'
            || ($payload['msg_type'] ?? null) !== 'task_handover_ack') {
            return;
        }

        $data = json_decode((string) ($payload['payload'] ?? ''), true);
        if (! is_array($data)) {
            return;
        }

        $handoverId = (string) ($data['handover_id'] ?? '');
        if ($handoverId === '') {
            return;
        }

        $task = WorkspaceTask::where('metadata->p2p_delegated->handover_id', $handoverId)->first();
        if (! $task) {
            return;
        }

        $meta = $task->metadata ?? [];
        if (isset($meta['p2p_delegated'])) {
            $meta['p2p_delegated']['status'] = 'acknowledged';
            $meta['p2p_delegated']['received_task_id'] = $data['received_task_id'] ?? null;
            $meta['p2p_delegated']['acknowledged_at'] = $data['received_at'] ?? now()->toISOString();
            $task->metadata = $meta;
            $task->save();
        }
    }
}
