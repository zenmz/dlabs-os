<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Widgets\AiChat\Exceptions\ContactAnswerRefused;
use App\Widgets\AiChat\Services\AiChatService;
use App\Widgets\AiChat\Support\KnownContacts;
use Illuminate\Support\Facades\Log;
use Illuminate\Validation\ValidationException;
use Throwable;

/**
 * Sisi PENJAWAB: mailbox `dagent`/`query` dari kontak dijawab `AiChatService::answerContact`
 * (sesi terisolasi, ADR-059) lalu dibalas via mailbox `dagent`/`reply` ke `sender` frame —
 * identitas yang diverifikasi daemon P2P, bukan `from` di payload yang bisa diisi siapa saja.
 * `sender` di luar direktori kontak dibuang tanpa balasan. Session id diturunkan dari `sender`,
 * jadi tiap kontak punya transkrip sendiri.
 */
class HandleAgentQuery
{
    public const GENERIC_ERROR = 'Asisten tak bisa menjawab saat ini.';

    public function __construct(
        private AiChatService $aiChat,
        private P2pAgentService $agent,
        private P2pService $p2p,
    ) {}

    public static function sessionIdFor(string $sender): string
    {
        return 'p2p-contact:'.substr(hash('sha256', $sender), 0, 24);
    }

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
        if (! is_array($data)) {
            return;
        }

        $id = (string) ($event['id'] ?? '');
        $sender = (string) ($event['sender'] ?? '');
        $question = (string) ($data['question'] ?? '');
        if ($id === '' || $sender === '' || $question === '') {
            return;
        }
        if (array_key_exists('from', $data) && (string) $data['from'] !== $sender) {
            return;
        }
        if (! KnownContacts::has($this->p2p, $sender)) {
            return;
        }

        try {
            $answer = $this->aiChat->answerContact(self::sessionIdFor($sender), $question)['reply'];
        } catch (ContactAnswerRefused $e) {
            $answer = $e->getMessage();
        } catch (ValidationException $e) {
            Log::warning('ai-chat: pertanyaan kontak tak terjawab: '.collect($e->errors())->flatten()->first());
            $answer = self::GENERIC_ERROR;
        } catch (Throwable $e) {
            report($e);
            $answer = self::GENERIC_ERROR;
        }

        try {
            $this->agent->respondTo($sender, $id, $answer);
        } catch (Throwable) {
            // Peer penanya mungkin sudah offline/timeout — best-effort, tak ada retry.
        }
    }
}
