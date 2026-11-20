<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\ProjectRef;

final readonly class PolicyRequest
{
    /** @param  array<string, mixed>  $args */
    public function __construct(
        public string $sender,
        public string $kind,
        public ProjectRef $project,
        public string $capabilityId = '',
        public array $args = [],
        public ?string $threadId = null,
    ) {}
}
