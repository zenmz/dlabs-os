<?php

namespace App\AgentMesh\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/** Something in the agent inboxes changed; carries no detail so the workspace reloads and notifies from the server. */
class AgentInboxChanged implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(public string $what) {}

    public function broadcastOn(): array
    {
        return [new Channel('agent-mesh')];
    }

    public function broadcastAs(): string
    {
        return 'agent-mesh.inbox-changed';
    }

    public function broadcastWith(): array
    {
        return ['what' => $this->what];
    }
}
