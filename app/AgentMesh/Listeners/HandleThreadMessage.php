<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Policy\MeshRateLimits;
use App\AgentMesh\Threads\AgentThreads;
use App\Events\P2pInboundEvent;
use Illuminate\Database\QueryException;
use PDOException;
use Throwable;

/** `agent.thread_open` and `agent.thread_close`; a crafted payload never throws, database errors do so the frame is replayed. */
class HandleThreadMessage
{
    public function __construct(
        private AgentThreads $threads,
        private AgentAuditLog $audit,
        private MeshRateLimits $limits,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        $type = $frame['msg_type'] ?? null;
        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== AgentMessages::APP
            || ! in_array($type, [AgentMessages::THREAD_OPEN, AgentMessages::THREAD_CLOSE], true)) {
            return;
        }

        $sender = $frame['sender'] ?? null;
        if (! is_string($sender) || $sender === '') {
            return;
        }
        $raw = $frame['payload'] ?? null;
        $data = is_string($raw) ? json_decode($raw, true) : null;

        try {
            $outcome = $type === AgentMessages::THREAD_OPEN
                ? $this->threads->receiveOpen($sender, $data)
                : $this->threads->receiveClose($sender, $data);
        } catch (QueryException|PDOException $e) {
            throw $e;
        } catch (Throwable $e) {
            report($e);
            $outcome = 'malformed';
        }

        if (in_array($outcome, ['stored', 'closed', 'duplicate', 'ignored'], true) || ! $this->limits->auditDrop($sender)) {
            return;
        }

        $id = $frame['id'] ?? null;
        $this->audit->record([
            'sender' => mb_substr($sender, 0, 64),
            'kind' => 'thread',
            'thread_id' => is_array($data) && is_string($data['thread_id'] ?? null) ? mb_substr($data['thread_id'], 0, 64) : null,
            'decision' => $outcome === 'rate' ? 'closed' : 'dropped',
            'reason' => in_array($outcome, ['not_member', 'rate'], true) ? $outcome : null,
            'summary' => $outcome,
            'message_id' => is_string($id) && $id !== '' ? AgentMessages::APP.':'.$id : null,
        ]);
    }
}
