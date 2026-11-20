<?php

namespace App\Widgets\AiChat\Listeners;

use App\AgentMesh\Events\AgentResultReceived;
use App\Widgets\AiChat\Models\AgentConfirmation;

/** A local action the owner approved may finish later; its final result lands on the confirmation row for agent_results. */
class RecordLocalConfirmationResult
{
    public function handle(AgentResultReceived $event): void
    {
        if ($event->from !== 'local') {
            return;
        }
        AgentConfirmation::query()->where('corr_id', $event->corrId)->where('target', 'local')
            ->update(['result' => json_encode(array_filter(['status' => $event->status, 'reason' => $event->reason, 'result' => $event->result], fn ($v) => $v !== null)), 'updated_at' => now()]);
    }
}
