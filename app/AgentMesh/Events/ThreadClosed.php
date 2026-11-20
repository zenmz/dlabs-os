<?php

namespace App\AgentMesh\Events;

use App\AgentMesh\Models\AgentThread;
use Illuminate\Foundation\Events\Dispatchable;

/** A thread closed on this node, for any reason; turns it still held are answered `closed`. */
class ThreadClosed
{
    use Dispatchable;

    public function __construct(public readonly AgentThread $thread) {}
}
