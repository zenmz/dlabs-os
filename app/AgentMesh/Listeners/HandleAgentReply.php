<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Inbound\ResultFields;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Policy\MeshRateLimits;
use App\AgentMesh\RefusalReason;
use App\Events\P2pInboundEvent;
use Illuminate\Support\Facades\DB;
use Throwable;

/** Matches `agent.answer`/`agent.action_result` to this node's outbound requests; anything else is dropped. */
class HandleAgentReply
{
    public const SOURCES_MAX = 20;

    public const SOURCE_MAX_CHARS = 500;

    public function __construct(
        private AgentAuditLog $audit,
        private MeshRateLimits $limits,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        $type = $frame['msg_type'] ?? null;
        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== AgentMessages::APP
            || ! in_array($type, [AgentMessages::ANSWER, AgentMessages::ACTION_RESULT], true)) {
            return;
        }

        $sender = $frame['sender'] ?? null;
        if (! is_string($sender) || $sender === '') {
            return;
        }
        $id = $frame['id'] ?? null;
        $messageId = is_string($id) && $id !== '' ? AgentMessages::APP.':'.$id : null;
        $raw = $frame['payload'] ?? null;
        $data = is_string($raw) ? json_decode($raw, true) : null;
        if (! is_array($data)) {
            $this->drop($sender, 'malformed', $messageId);

            return;
        }

        $corrId = $data['corr_id'] ?? null;
        $status = $data['status'] ?? null;
        $reason = $data['reason'] ?? null;
        $allowed = $type === AgentMessages::ANSWER ? AgentMessages::ANSWER_STATUSES : AgentMessages::ACTION_STATUSES;
        if (! is_string($corrId) || ! in_array($status, $allowed, true)
            || ($reason !== null && (! is_string($reason) || RefusalReason::tryFrom($reason) === null))) {
            $this->drop($sender, 'malformed', $messageId);

            return;
        }

        $result = $this->result($type, $data);
        if ($result === null) {
            $this->drop($sender, 'malformed', $messageId);

            return;
        }

        $outcome = DB::transaction(function () use ($corrId, $sender, $type, $status, $reason, $result) {
            $row = AgentOutbound::query()->lockForUpdate()->find($corrId);
            if ($row === null || $row->recipient !== $sender) {
                return 'unmatched';
            }
            if ($row->answered_at !== null) {
                // our own deadline ended it as expired; the peer's real outcome still wins and is audited
                if ($row->kind === 'action' && $type === AgentMessages::ACTION_RESULT && $row->status === 'failed'
                    && $row->reason === RefusalReason::Expired->value && $status !== 'pending_approval') {
                    $row->update(['status' => $status, 'reason' => $reason, 'result' => $result, 'answered_at' => now()]);

                    return 'late';
                }

                return 'duplicate';
            }
            $expected = $status === 'pending_approval' ? 'action' : ($type === AgentMessages::ANSWER ? 'ask' : 'action');
            if ($row->kind !== $expected) {
                return 'unmatched';
            }

            if ($status === 'pending_approval') {
                $row->update(['status' => $status]);

                return 'progress';
            }

            $row->update(['status' => $status, 'reason' => $reason, 'result' => $result, 'answered_at' => now()]);

            return 'final';
        }, 5);

        if ($outcome === 'unmatched') {
            $this->drop($sender, 'unmatched', $messageId);
        }
        if ($outcome === 'late') {
            $this->audit->record(['sender' => $sender, 'kind' => 'action', 'corr_id' => $corrId, 'message_id' => $messageId,
                'decision' => 'late_result', 'reason' => $reason, 'summary' => 'Result arrived after the local deadline: '.$status]);
        }
        if (! in_array($outcome, ['final', 'late'], true)) {
            return;
        }

        try {
            AgentResultReceived::dispatch($corrId, $status, $reason, $result, $sender);
        } catch (Throwable $e) {
            report($e);
        }
    }

    private function drop(string $sender, string $cause, ?string $messageId): void
    {
        if (! $this->limits->auditDrop($sender)) {
            return;
        }

        $this->audit->record([
            'sender' => mb_substr($sender, 0, 64),
            'kind' => 'reply',
            'decision' => 'dropped',
            'summary' => $cause,
            'message_id' => $messageId,
        ]);
    }

    /** @return array<string, mixed>|null */
    private function result(string $type, array $data): ?array
    {
        if ($type === AgentMessages::ANSWER) {
            $text = $data['text'] ?? '';
            $sources = $data['sources'] ?? [];
            if (! is_string($text) || ! is_array($sources) || ! array_is_list($sources) || count($sources) > self::SOURCES_MAX) {
                return null;
            }
            foreach ($sources as $source) {
                if (! is_string($source) || mb_strlen($source) > self::SOURCE_MAX_CHARS) {
                    return null;
                }
            }

            $structured = $data['data'] ?? null;
            if ($structured !== null && (! is_array($structured) || ($structured !== [] && array_is_list($structured))
                || strlen((string) json_encode($structured)) > ResultFields::DATA_MAX_BYTES)) {
                return null;
            }

            return [
                'text' => mb_substr($text, 0, AgentMessages::TEXT_MAX),
                'sources' => $sources,
                'data' => $structured,
                'thread_id' => is_string($data['thread_id'] ?? null) ? $data['thread_id'] : null,
                'turn' => is_int($data['turn'] ?? null) ? $data['turn'] : null,
            ];
        }

        $summary = $data['summary'] ?? '';
        $artifacts = $data['artifacts'] ?? [];
        if (! is_string($summary) || ! is_array($artifacts)) {
            return null;
        }
        $encoded = json_encode($artifacts);
        if ($encoded === false || strlen($encoded) > 200_000) {
            return null;
        }

        return ['summary' => mb_substr($summary, 0, AgentMessages::TEXT_MAX), 'artifacts' => $artifacts];
    }
}
