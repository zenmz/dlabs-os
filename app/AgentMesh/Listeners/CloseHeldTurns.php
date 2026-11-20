<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Events\ThreadClosed;
use App\AgentMesh\Inbound\InboundRequests;

class CloseHeldTurns
{
    public function __construct(private InboundRequests $inbound) {}

    public function handle(ThreadClosed $event): void
    {
        $this->inbound->closeHeld($event->thread);
    }
}
