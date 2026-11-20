<?php

namespace App\AgentMesh\Events;

use Illuminate\Foundation\Events\Dispatchable;

/** On the assigner's node: `task.ack`, `task.reject`, `task.status`, or `task.released` from an assignee. */
class TaskEventReceived
{
    use Dispatchable;

    /** @param  array<string, mixed>  $payload */
    public function __construct(
        public readonly string $type,
        public readonly string $taskRef,
        public readonly string $assignee,
        public readonly array $payload,
    ) {}
}
