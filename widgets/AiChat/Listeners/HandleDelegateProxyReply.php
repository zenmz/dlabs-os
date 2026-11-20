<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use App\Widgets\AiChat\Exceptions\ContactAnswerRefused;
use App\Widgets\AiChat\Services\AiChatService;
use App\Widgets\AiChat\Services\DelegateService;
use App\Widgets\AiChat\Support\KnownContacts;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Log;
use Illuminate\Validation\ValidationException;
use Throwable;

/** HUMAN→AI path: while the owner is away with delegation on, the local assistant replies in their name (tagged `origin: ai_proxy`). */
class HandleDelegateProxyReply
{
    public function __construct(
        private AiChatService $aiChat,
        private P2pService $p2p,
        private DelegateService $delegate,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $event = $event->payload;
        if (($event['type'] ?? null) !== 'change') {
            return;
        }

        $topic = (string) ($event['topic'] ?? '');
        $key = (string) ($event['key'] ?? '');
        // Only `msg:{author}:{ts}` entries; other doc entries (receipt, meta, reaction) are ignored.
        if ($topic === '' || ! str_starts_with($key, 'msg:')) {
            return;
        }

        $value = $event['value'] ?? null;
        if (is_string($value)) {
            $value = json_decode($value, true);
        }
        if (! is_array($value)) {
            return;
        }

        // Avoid reply loops with our own proxied messages.
        if (($value['origin'] ?? 'human') === 'ai_proxy') {
            return;
        }

        // Never answer our own messages.
        $author = explode(':', $key)[1] ?? '';
        $text = (string) ($value['text'] ?? '');
        if ($text === '' || $author === '' || $author === $this->selfId()) {
            return;
        }

        if (! $this->delegate->enabled() || ! $this->p2p->isAway()) {
            return;
        }
        if (! KnownContacts::has($this->p2p, $author)) {
            return;
        }

        try {
            $reply = $this->aiChat->answerContact('p2p-delegate:'.$topic, $text)['reply'];
        } catch (ContactAnswerRefused) {
            return;
        } catch (ValidationException $e) {
            Log::warning('ai-chat: DChat proxy unanswered: '.collect($e->errors())->flatten()->first());

            return;
        } catch (Throwable $e) {
            report($e);

            return; // best-effort: stay silent when the assistant fails
        }
        if (trim($reply) === '') {
            return;
        }

        try {
            $this->p2p->docPut($topic, 'msg:'.$this->selfId().':'.(int) (microtime(true) * 1000), [
                'text' => $reply,
                'origin' => 'ai_proxy',
            ]);
        } catch (Throwable) {
            // peer offline or daemon failed; best-effort, no retry
        }
    }

    // Static: the long-running listener's daemon identity never changes, so skip an HTTP call per message.
    private static ?string $selfIdCache = null;

    private function selfId(): string
    {
        if (self::$selfIdCache === null) {
            self::$selfIdCache = (string) (Http::acceptJson()->get($this->p2p->daemonBase().'/identity')
                ->json('endpoint_id') ?? '');
        }

        return self::$selfIdCache;
    }
}
