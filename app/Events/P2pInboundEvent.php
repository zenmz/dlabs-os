<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/** One raw SSE `/events` event from the p2pd daemon, pushed by `p2p:listen`; listeners filter on `payload['type']`. */
class P2pInboundEvent
{
    use Dispatchable;

    public function __construct(public readonly array $payload) {}
}
