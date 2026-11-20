<?php

namespace App\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/** Emitted only when `recompute()` actually changes an entitlement; public channel, broadcast without the queue. */
class EntitlementChanged implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(
        public string $productId,
        public string $licenseId,
        public string $state,
    ) {}

    public function broadcastOn(): array
    {
        return [new Channel('licenses')];
    }

    public function broadcastAs(): string
    {
        return 'license.entitlement-changed';
    }

    public function broadcastWith(): array
    {
        return [
            'product_id' => $this->productId,
            'license_id' => $this->licenseId,
            'state' => $this->state,
        ];
    }
}
