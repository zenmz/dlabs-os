<?php

namespace App\AgentMesh\Sweeper;

use App\AgentMesh\Answering\ScopedTokens;
use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Inbound\ReplySender;
use App\AgentMesh\Mesh\AgentCardAnnouncer;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Policy\ApprovalTokens;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Tasks\TaskInbox;
use App\AgentMesh\Threads\AgentThreads;
use Throwable;

/** Periodic housekeeping: retries, expiry, stuck decisions, unsent replies, thread wall clocks, and log retention. */
class AgentMeshSweeper
{
    public function __construct(
        private InboundRequests $inbound,
        private ApprovalQueue $approvals,
        private ApprovalTokens $tokens,
        private ReplySender $replies,
        private AgentThreads $threads,
        private TaskInbox $tasks,
        private AgentAuditLog $audit,
        private AgentRegistry $registry,
        private AgentCardAnnouncer $announcer,
        private ScopedTokens $scoped,
    ) {}

    /** @return array<string, int> */
    public function tick(): array
    {
        $counts = [];
        foreach ([
            'recovered' => fn () => $this->approvals->recoverStuck(),
            'expired' => fn () => $this->approvals->expire(),
            'retried_reads' => fn () => $this->inbound->retryQueued(),
            'retried_actions' => fn () => $this->approvals->retryApproved(),
            'waits_expired' => fn () => $this->inbound->expireWaiting() + $this->approvals->expireWaiting(),
            'async_expired' => fn () => $this->approvals->expireAsync((int) config('agent_mesh.async_max_minutes', 240))
                + $this->registry->expireLocal((int) config('agent_mesh.async_max_minutes', 240)),
            'resent' => fn () => $this->resendUnsent(),
            'threads_closed' => fn () => $this->threads->closeExpired(),
            'held_turns' => fn () => $this->inbound->sweepHeld(),
            'handovers_expired' => fn () => $this->tasks->expireHandovers(),
            'cards_announced' => fn () => (int) $this->announcer->announceIfChanged(),
            'tokens_pruned' => fn () => $this->tokens->prune() + $this->scoped->prune(),
            'audit_pruned' => fn () => $this->audit->prune(),
        ] as $name => $step) {
            try {
                $counts[$name] = (int) $step();
            } catch (Throwable $e) {
                report($e);
                $counts[$name] = -1;
            }
        }

        return $counts;
    }

    public function resendUnsent(int $limit = 50): int
    {
        $sent = 0;
        $rows = AgentInbound::query()->whereNotNull('reply')->whereNull('reply_sent_at')
            ->where('updated_at', '<', now()->subMinute())->orderBy('id')->limit($limit)->get();
        foreach ($rows as $row) {
            $sent += $this->replies->resend($row) ? 1 : 0;
        }

        return $sent;
    }
}
