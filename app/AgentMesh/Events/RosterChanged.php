<?php

namespace App\AgentMesh\Events;

use App\AgentMesh\ProjectRef;
use Illuminate\Foundation\Events\Dispatchable;

/** A project roster was stored or replaced; card announcement and policy caches react to it. */
class RosterChanged
{
    use Dispatchable;

    /**
     * @param  list<string>  $added
     * @param  list<string>  $removed
     */
    public function __construct(
        public readonly ProjectRef $project,
        public readonly array $added,
        public readonly array $removed,
    ) {}
}
