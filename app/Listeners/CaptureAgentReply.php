<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pAgentService;
use Illuminate\Support\Facades\Cache;

/** Asker side: stores an incoming `dagent`/`reply` mailbox in Cache for `P2pAgentService::waitForReply()`; short TTL. */
class CaptureAgentReply
{
    public function handle(P2pInboundEvent $event): void
    {
        $event = $event->payload;
        if (($event['type'] ?? null) !== 'mailbox'
            || ($event['app'] ?? null) !== 'dagent'
            || ($event['msg_type'] ?? null) !== 'reply') {
            return;
        }

        $data = json_decode((string) ($event['payload'] ?? ''), true);
        $id = (string) ($data['in_reply_to'] ?? '');
        $answer = (string) ($data['answer'] ?? '');
        if ($id === '') {
            return;
        }

        Cache::put(P2pAgentService::replyCacheKey($id), $answer, now()->addSeconds(30));
    }
}
