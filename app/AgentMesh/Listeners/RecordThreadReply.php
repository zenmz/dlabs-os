<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Inbound\ResultFields;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Threads\AgentThreads;

/** Keeps each answered thread turn for the thread monitor, on the opener's node and on a participant that asked back. */
class RecordThreadReply
{
    public function __construct(private AgentThreads $threads) {}

    public function handle(AgentResultReceived $event): void
    {
        $row = AgentOutbound::query()->find($event->corrId);
        $thread = $row?->thread_id !== null ? $this->threads->forSender($row->thread_id, $event->from) : null;
        if ($thread === null || $row->turn === null) {
            return;
        }

        $this->threads->recordTurn($thread, $row->turn, $event->from, 'in', $row->capability, $event->status, ResultFields::text($event->result));
        if ($event->status === 'closed' && $thread->state !== 'closed') {
            $thread->update(['state' => 'closed', 'close_reason' => $event->reason ?? 'policy']);
        }
    }
}
