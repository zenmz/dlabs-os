<?php

namespace App\Plugins\DChat\Listeners;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Models\ChatGroup;
use App\Plugins\DChat\Support\DChatMailbox;
use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

// Group copies are folded here rather than in the browser: only the server frame says who really sent it.
class GroupMailboxFoldListener
{
    private const HEX64 = '/^[0-9a-f]{64}$/';

    public function __construct(private readonly P2pService $p2p) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        if (($frame['type'] ?? null) !== 'mailbox'
            || ($frame['app'] ?? null) !== DChatMailbox::APP
            || ($frame['msg_type'] ?? null) !== DChatMailbox::TYPE_GROUP_MSG) {
            return;
        }

        $p = json_decode((string) ($frame['payload'] ?? ''), true);
        $sender = (string) ($frame['sender'] ?? '');
        if (! is_array($p) || ! $this->wellFormed($p) || $p['author'] !== $sender) {
            return;
        }

        $group = $this->groupFor($p['topic']);
        if ($group === null || ! in_array($sender, $group->members ?? [], true) || empty($group->keys)) {
            return;
        }

        try {
            // Oldest first: the kernel encrypts with the key registered last.
            foreach (array_reverse($group->keys) as $key) {
                $this->p2p->setDocKeyHex($group->topic, $key['hex']);
            }
            $this->p2p->docPut($group->topic, "msg:{$p['author']}:{$p['ts']}", $this->value($p));
        } catch (Throwable $e) {
            Log::warning('GroupMailboxFoldListener: salinan pesan grup gagal ditulis ke doc', [
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);

            return;
        }

        $this->pullFileBytes($p);
    }

    private function wellFormed(array $p): bool
    {
        return is_string($p['topic'] ?? null) && preg_match(self::HEX64, $p['topic'])
            && is_string($p['author'] ?? null) && preg_match(self::HEX64, $p['author'])
            && is_numeric($p['ts'] ?? null) && (int) $p['ts'] > 0;
    }

    private function groupFor(string $topic): ?ChatGroup
    {
        try {
            $owner = $this->p2p->endpointId();
        } catch (Throwable) {
            return null;
        }

        return ChatGroup::query()->where('owner_endpoint_id', $owner)->where('topic', $topic)->first();
    }

    private function value(array $p): array
    {
        if (isset($p['file']) && is_array($p['file'])) {
            return ['file' => $p['file'], 'origin' => 'human'];
        }
        if (isset($p['sys']) && is_array($p['sys'])) {
            return ['text' => (string) ($p['text'] ?? ''), 'sys' => $p['sys'], 'origin' => 'human'];
        }

        return ['text' => (string) ($p['text'] ?? ''), 'replyTo' => $p['replyTo'] ?? null, 'origin' => 'human'];
    }

    private function pullFileBytes(array $p): void
    {
        $id = $p['file']['id'] ?? null;
        if (! is_string($id) || $id === '' || $this->p2p->blobHas($id)) {
            return;
        }

        try {
            $this->p2p->blobPull($p['author'], $id);
        } catch (Throwable $e) {
            Log::info('GroupMailboxFoldListener: byte file grup menyusul saat pengirim online', [
                'blob' => $id,
                'error' => $e->getMessage(),
            ]);
        }
    }
}
