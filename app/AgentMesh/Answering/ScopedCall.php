<?php

namespace App\AgentMesh\Answering;

use App\AgentMesh\ProjectRef;

/** What a scoped tool may see during one model answer: the asking peer, its project, and the bound repo, nothing else. */
final readonly class ScopedCall
{
    public function __construct(
        public string $capability,
        public string $sender,
        public ProjectRef $project,
        public ?string $threadId,
        public ?string $repoPath,
    ) {}
}
