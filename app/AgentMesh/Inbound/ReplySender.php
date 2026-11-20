<?php

namespace App\AgentMesh\Inbound;

use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Models\AgentInbound;
use App\Services\P2pService;
use Illuminate\Support\Facades\DB;
use Throwable;

/** Sends a reply for an inbound request; the reply is also stored on the row so a redelivered request gets it again. */
class ReplySender
{
    public function __construct(private P2pService $p2p) {}

    /**
     * Stores the reply on the row and sends it; inside a transaction the send waits for the commit. True when sent,
     * or queued for after the commit; false when the send failed and waits for the sweeper.
     *
     * @param  array<string, mixed>  $reply  `status` plus the message fields
     */
    public function send(AgentInbound $row, string $type, array $reply): bool
    {
        $payload = array_filter(
            ['corr_id' => $row->corr_id, 'thread_id' => $row->thread_id, 'turn' => $row->turn] + $reply,
            fn ($v) => $v !== null,
        );
        $row->update(['reply' => ['type' => $type, 'payload' => $payload], 'reply_sent_at' => null]);
        if (DB::transactionLevel() > 0) {
            // no mailbox HTTP while holding the SQLite write lock; a rollback discards the reply, a failed send after commit is resent by the sweeper
            DB::afterCommit(fn () => $this->resend($row->fresh() ?? $row));

            return true;
        }

        return $this->resend($row);
    }

    /** A reply for a request that was refused before any row was stored. */
    public function sendWithoutRow(string $recipient, string $type, string $corrId, array $payload): void
    {
        try {
            $this->p2p->mailboxSend($recipient, AgentMessages::APP, $type, $type.':'.$corrId.':'.$payload['status'], ['corr_id' => $corrId] + $payload);
        } catch (Throwable $e) {
            report($e);
        }
    }

    public function resend(AgentInbound $row): bool
    {
        $reply = (array) $row->reply;
        if (! isset($reply['type'], $reply['payload']['status'])) {
            return false;
        }

        try {
            $this->p2p->mailboxSend(
                $row->sender,
                AgentMessages::APP,
                $reply['type'],
                $reply['type'].':'.$row->corr_id.':'.$reply['payload']['status'],
                $reply['payload'],
            );
            $row->update(['reply_sent_at' => now()]);

            return true;
        } catch (Throwable $e) {
            report($e);

            return false;
        }
    }
}
