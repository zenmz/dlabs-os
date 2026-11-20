<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

/** Folds incoming `dchat` mailbox messages into the CRDT doc under the same `msg:{author}:{ts}` key as gossip, so they persist with no browser tab open. */
class MailboxMessageFoldListener
{
    public function __construct(private readonly P2pService $p2p) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== 'dchat') {
            return;
        }
        if (($frame['msg_type'] ?? null) !== 'msg') {
            return;
        }

        $p = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($p) || empty($p['topic']) || empty($p['author']) || ! isset($p['ts'])) {
            return;
        }

        try {
            // register the 1:1 encryption key first so server-side writes are encrypted too
            $this->p2p->setDocKey($p['topic'], (string) $p['author']);
            $value = isset($p['file'])
                ? ['file' => $p['file'], 'origin' => 'human']
                : ['text' => $p['text'] ?? '', 'replyTo' => $p['replyTo'] ?? null, 'origin' => 'human'];
            $this->p2p->docPut($p['topic'], "msg:{$p['author']}:{$p['ts']}", $value);
        } catch (Throwable $e) {
            Log::warning('MailboxMessageFoldListener: failed to fold mailbox message into doc', [
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }

        $this->pullFileBytes($p);
    }

    // Best-effort and outside the fold try/catch: file bytes are pulled separately from the sender.
    private function pullFileBytes(array $p): void
    {
        $id = $p['file']['id'] ?? null;

        if (! is_string($id) || $id === '' || $this->p2p->blobHas($id)) {
            return;
        }

        try {
            $this->p2p->blobPull((string) $p['author'], $id);
        } catch (Throwable $e) {
            Log::info('MailboxMessageFoldListener: file bytes not pullable yet, will retry when the sender is online', [
                'blob' => $id,
                'peer' => $p['author'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }
}
