<?php

namespace App\AgentMesh\Registry;

use App\AgentMesh\ProjectRef;

/** Who asks: the node owner, or a peer for one project (and optionally one thread). */
final readonly class Caller
{
    private function __construct(
        public ?string $peer,
        public ?ProjectRef $project,
        public ?string $threadId,
    ) {}

    public static function owner(): self
    {
        return new self(null, null, null);
    }

    public static function peer(string $endpointId, ProjectRef $project, ?string $threadId = null): self
    {
        return new self($endpointId, $project, $threadId);
    }

    public function isOwner(): bool
    {
        return $this->peer === null;
    }
}
