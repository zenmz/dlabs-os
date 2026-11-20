<?php

namespace App\AgentMesh\Events;

use Illuminate\Foundation\Events\Dispatchable;

/** The final answer or action result for an outbound `corr_id`, so a local caller of a `pending` invoke can continue. */
class AgentResultReceived
{
    use Dispatchable;

    /** @param  array<string, mixed>  $result */
    public function __construct(
        public readonly string $corrId,
        public readonly string $status,
        public readonly ?string $reason,
        public readonly array $result,
        public readonly string $from,
    ) {}
}
