<?php

namespace App\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/** Emitted when `window_layout` is committed; public channel, broadcast without the queue. */
class WindowLayoutUpdated implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(
        public array $layout,
        /** Sender tab id, echoed back so receivers can ignore their own updates. */
        public ?string $originId = null,
    ) {}

    public function broadcastOn(): array
    {
        return [new Channel('window-layout')];
    }

    public function broadcastAs(): string
    {
        return 'window-layout.updated';
    }

    public function broadcastWith(): array
    {
        return [...$this->layout, 'originId' => $this->originId];
    }
}
