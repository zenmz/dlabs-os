<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pAgentService;
use App\Widgets\AiChat\Services\AiChatService;
use Throwable;

/**
 * Sisi PENJAWAB: mailbox `dagent`/`query` masuk (dari `p2p:listen`) → lempar ke sesi
 * Claude lokal (konteks node ini sendiri — task DCode, memory, dst, TANPA data assignment
 * terpusat, lihat plan) → balas via mailbox `dagent`/`reply`. Satu session id sintetis
 * dipakai bersama semua query masuk (`p2p-agent-query`) — MVP, bukan isolasi per-penanya
 * (lihat "tidak dikerjakan di round ini" di plan).
 */
class HandleAgentQuery
{
    private const SESSION_ID = 'p2p-agent-query';

    public function __construct(
        private AiChatService $aiChat,
        private P2pAgentService $agent,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $event = $event->payload;
        if (($event['type'] ?? null) !== 'mailbox'
            || ($event['app'] ?? null) !== 'dagent'
            || ($event['msg_type'] ?? null) !== 'query') {
            return;
        }

        // payload mailbox = string opaque (json_encode dari sisi pengirim).
        $data = json_decode((string) ($event['payload'] ?? ''), true);
        $id = (string) ($event['id'] ?? '');
        $asker = (string) ($data['from'] ?? '');
        $question = (string) ($data['question'] ?? '');
        if ($id === '' || $asker === '' || $question === '') {
            return;
        }

        try {
            $answer = $this->aiChat->sendMessage(self::SESSION_ID, $question)['reply'];
        } catch (Throwable $e) {
            $answer = 'Asisten tak bisa menjawab saat ini ('.$e->getMessage().').';
        }

        try {
            $this->agent->respondTo($asker, $id, $answer);
        } catch (Throwable) {
            // Peer penanya mungkin sudah offline/timeout — best-effort, tak ada retry.
        }
    }
}
