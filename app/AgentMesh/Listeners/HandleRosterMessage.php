<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Policy\MeshRateLimits;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use Illuminate\Database\QueryException;
use PDOException;
use Throwable;

/** A peer-crafted payload never throws; database errors do, so the frame stays un-acked and is replayed. */
class HandleRosterMessage
{
    public function __construct(
        private ProjectRoster $roster,
        private AgentAuditLog $audit,
        private MeshRateLimits $limits,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        if (($frame['type'] ?? null) !== 'mailbox'
            || ($frame['app'] ?? null) !== ProjectRoster::APP
            || ($frame['msg_type'] ?? null) !== ProjectRoster::TYPE) {
            return;
        }

        $sender = $frame['sender'] ?? null;
        if (! is_string($sender) || $sender === '') {
            return;
        }
        $id = $frame['id'] ?? null;
        $messageId = is_string($id) && $id !== '' ? ProjectRoster::APP.':'.$id : null;

        try {
            $raw = $frame['payload'] ?? null;
            $outcome = $this->roster->receive($sender, is_string($raw) ? json_decode($raw, true) : null);
        } catch (QueryException|PDOException $e) {
            throw $e;
        } catch (Throwable $e) {
            report($e);
            $outcome = 'malformed';
        }

        if ($outcome === 'stored' || $outcome === 'stale' || ! $this->limits->auditDrop($sender)) {
            return;
        }

        $this->audit->record([
            'sender' => mb_substr($sender, 0, 64),
            'kind' => 'roster',
            'decision' => 'dropped',
            'summary' => $outcome,
            'message_id' => $messageId,
        ]);
    }
}
