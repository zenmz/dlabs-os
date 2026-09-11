<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/**
 * Satu event mentah dari SSE `/events` daemon p2pd (message/edit/reaction/presence/
 * agent_query/agent_reply/resync/…), didorong `php artisan p2p:listen` — proses residen
 * kedua yang membuat Laravel ikut hadir di jalur panas SSE (bukan cuma browser⇄daemon
 * langsung). Listener yang peduli tipe tertentu filter sendiri dari `payload['type']`
 * (lihat app/Listeners/).
 */
class P2pInboundEvent
{
    use Dispatchable;

    public function __construct(public readonly array $payload) {}
}
