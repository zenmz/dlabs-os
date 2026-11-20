<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use Illuminate\Database\QueryException;
use PDOException;
use Throwable;

/** Keeps cards only from peers sharing a project; contacts without one see and send no cards. */
class HandleAgentCard
{
    public function __construct(
        private PeerCards $cards,
        private ProjectRoster $roster,
        private AgentAuditLog $audit,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        if (($frame['type'] ?? null) !== 'mailbox'
            || ($frame['app'] ?? null) !== AgentMessages::APP
            || ($frame['msg_type'] ?? null) !== AgentMessages::CARD) {
            return;
        }

        $sender = $frame['sender'] ?? null;
        if (! is_string($sender) || $sender === '') {
            return;
        }

        try {
            if ($this->roster->sharedProjects($sender) === []) {
                $outcome = 'not_member';
            } else {
                $raw = $frame['payload'] ?? null;
                $outcome = $this->cards->store($sender, is_string($raw) ? json_decode($raw, true) : null);
            }
        } catch (QueryException|PDOException $e) {
            throw $e;
        } catch (Throwable $e) {
            report($e);
            $outcome = 'malformed';
        }

        if ($outcome === 'stored') {
            return;
        }

        $id = $frame['id'] ?? null;
        $this->audit->record([
            'sender' => mb_substr($sender, 0, 64),
            'kind' => 'card',
            'decision' => 'dropped',
            'reason' => $outcome === 'not_member' ? 'not_member' : null,
            'summary' => $outcome,
            'message_id' => is_string($id) && $id !== '' ? AgentMessages::APP.':'.$id : null,
        ]);
    }
}
