<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pAgentService;
use Illuminate\Support\Facades\Cache;

/**
 * Sisi PENANYA: tangkap mailbox `dagent`/`reply` masuk (dari `p2p:listen`), taruh di
 * `Cache` supaya `P2pAgentService::waitForReply()` (dipanggil dari `AskPeerAgentTool` yang
 * lagi blocking synchronous di tengah tool-call MCP) bisa menemukannya. TTL pendek —
 * jawaban yang telat/tak pernah diambil otomatis basi.
 */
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

        // payload mailbox = string opaque (json_encode dari sisi pengirim).
        $data = json_decode((string) ($event['payload'] ?? ''), true);
        $id = (string) ($data['in_reply_to'] ?? '');
        $answer = (string) ($data['answer'] ?? '');
        if ($id === '') {
            return;
        }

        Cache::put(P2pAgentService::replyCacheKey($id), $answer, now()->addSeconds(30));
    }
}
