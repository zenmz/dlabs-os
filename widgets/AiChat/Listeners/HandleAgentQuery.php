<?php

namespace App\Widgets\AiChat\Listeners;

use App\AgentMesh\Policy\AgentPolicy;
use App\Events\P2pInboundEvent;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Widgets\AiChat\Exceptions\ContactAnswerRefused;
use App\Widgets\AiChat\Services\AiChatService;
use App\Widgets\AiChat\Support\KnownContacts;
use Illuminate\Support\Facades\Log;
use Illuminate\Validation\ValidationException;
use Throwable;

/** Replies to the frame `sender` (verified by the P2P daemon), never to the spoofable payload `from`. */
class HandleAgentQuery
{
    public const GENERIC_ERROR = 'The assistant cannot answer right now.';

    public const REFUSED = 'The assistant answers only members of a shared project.';

    public function __construct(
        private AiChatService $aiChat,
        private P2pAgentService $agent,
        private P2pService $p2p,
        private AgentPolicy $policy,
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

        $refusal = $this->policy->decideLegacy($sender);
        if ($refusal !== null) {
            $this->policy->auditRefusal([
                'sender' => $sender,
                'kind' => 'legacy_query',
                'decision' => 'denied',
                'reason' => $refusal,
                'message_id' => 'dagent:'.$id,
            ]);
            try {
                $this->agent->respondTo($sender, $id, self::REFUSED);
            } catch (Throwable) {
            }

            return;
        }

        try {
            $answer = $this->aiChat->answerContact(self::sessionIdFor($sender), $question)['reply'];
        } catch (ContactAnswerRefused $e) {
            $answer = $e->getMessage();
        } catch (ValidationException $e) {
            Log::warning('ai-chat: contact question unanswered: '.collect($e->errors())->flatten()->first());
            $answer = self::GENERIC_ERROR;
        } catch (Throwable $e) {
            report($e);
            $answer = self::GENERIC_ERROR;
        }

        try {
            $this->agent->respondTo($sender, $id, $answer);
        } catch (Throwable) {
            // Asking peer may be offline or timed out; best-effort, no retry.
        }
    }
}
