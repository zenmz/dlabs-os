<?php

namespace App\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/** An order frame was processed from the mailbox; deliberately carries no detail so the frontend reloads from the server. */
class OrderInboxChanged implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(public string $msgType) {}

    public function broadcastOn(): array
    {
        return [new Channel('dmarket-orders')];
    }

    public function broadcastAs(): string
    {
        return 'dmarket.order-inbox-changed';
    }

    public function broadcastWith(): array
    {
        return ['msg_type' => $this->msgType];
    }
}
