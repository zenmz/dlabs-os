<?php

namespace App\AgentMesh\Inbound;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\ApprovalTokens;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PolicyGates;
use App\AgentMesh\Policy\PolicyRequest;
use App\AgentMesh\Policy\RepoBindings;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Threads\AgentThreads;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Support\Facades\DB;

/** Peer actions waiting for the owner; approval re-checks membership and runs through a one-shot token. */
class ApprovalQueue
{
    public const EXPIRY_DAYS = 7;

    public function __construct(
        private ProjectRoster $roster,
        private ContactOverrides $overrides,
        private ApprovalTokens $tokens,
        private AgentRegistry $registry,
        private InboundRequests $inbound,
        private ReplySender $replies,
        private AgentAuditLog $audit,
        private AgentThreads $threads,
        private AgentPolicy $policy,
        private PolicyGates $gates,
        private RepoBindings $repos,
    ) {}

    /** @return Collection<int, AgentInbound> */
    public function pending(): Collection
    {
        return AgentInbound::query()->where('state', 'pending_approval')->orderBy('created_at')->get();
    }

    /** @return array{status: string, reason?: string} */
    public function approve(string $sender, string $corrId): array
    {
        $row = $this->claim($sender, $corrId);
        if ($row === null) {
            return ['status' => 'not_pending'];
        }
        if ($this->pastDeadline($row)) {
            return $this->finish($row, 'rejected', RefusalReason::Expired, 'approved');
        }

        if ($this->overrides->isBlocked($sender)) {
            return $this->finish($row, 'rejected', RefusalReason::Blocked, 'approved');
        }
        if (! $this->roster->isMember($sender, $row->projectRef())) {
            return $this->finish($row, 'rejected', RefusalReason::NotMember, 'approved');
        }
        $request = new PolicyRequest($sender, 'action', $row->projectRef(), $row->capability, (array) $row->args, $row->thread_id);
        if (($reason = $this->policy->standing($request, 'action')) !== null) {
            return $this->finish($row, 'rejected', $reason, 'approved');
        }
        if ($this->gates->isRepoScoped($row->capability)) {
            $path = $this->repos->bound($row->projectRef());
            if ($path === null) {
                return $this->finish($row, 'rejected', RefusalReason::RepoUnlinked, 'approved');
            }
            $row->update(['repo_path' => $path]);
        }

        $token = $this->tokens->issue($sender, $corrId, $row->capability, $row->args_hash);

        return $this->runApproved($row, $token);
    }

    public function reject(string $sender, string $corrId): array
    {
        $row = $this->claim($sender, $corrId);

        return $row === null ? ['status' => 'not_pending'] : $this->finish($row, 'rejected', RefusalReason::OwnerRejected, 'rejected');
    }

    /** Runs an approved action exactly once; a token that does not match the stored request is refused. */
    private function runApproved(AgentInbound $row, string $token): array
    {
        if (! $this->tokens->consume($token, $row->sender, $row->corr_id, $row->capability, $row->args_hash)) {
            return $this->finish($row, 'rejected', RefusalReason::Expired, 'approved');
        }

        return $this->run($row);
    }

    /**
     * Finishes an approved action whose handler returned `pending` (a long-running job): sends `agent.action_result`
     * once and audits it. False when the action is not running asynchronously or is another capability's.
     */
    public function complete(string $sender, string $corrId, string $capability, AgentResult $result): bool
    {
        $claimed = DB::table('agent_inbound')->where('sender', $sender)->where('corr_id', $corrId)
            ->where('capability', $capability)->where('state', 'running_async')
            ->update(['state' => 'completing', 'updated_at' => now()]);
        if ($claimed !== 1) {
            return false;
        }
        $row = AgentInbound::query()->where('sender', $sender)->where('corr_id', $corrId)->first();
        $status = in_array($result->status, ['done', 'failed', 'unavailable', 'rejected'], true) ? $result->status : 'failed';
        $this->finish($row, $status, $result->reason, null, $result->result ?? []);

        return true;
    }

    /** Ends asynchronous actions running past their capability's async limit as `failed` / `expired`; called by the sweeper. */
    public function expireAsync(): int
    {
        $count = 0;
        $rows = AgentInbound::query()->where('state', 'running_async')->where('updated_at', '<', now()->subMinute())->get();
        foreach ($rows as $row) {
            $minutes = $this->registry->capability($row->capability)?->asyncMinutes() ?? Capability::defaultAsyncMinutes();
            if ($row->updated_at->gte(now()->subMinutes($minutes)) && ! $this->pastDeadline($row)) {
                continue;
            }
            $count += $this->complete($row->sender, $row->corr_id, $row->capability, new AgentResult('failed', $row->corr_id, ['summary' => 'The action expired.'], RefusalReason::Expired)) ? 1 : 0;
        }

        return $count;
    }

    /** Approved actions whose handler had no model daemon run again here; called by the sweeper. */
    public function retryApproved(int $limit = 20): int
    {
        $done = 0;
        foreach (AgentInbound::query()->where('state', 'approved_waiting')->orderBy('id')->limit($limit)->get() as $row) {
            $claimed = DB::table('agent_inbound')->where('id', $row->id)->where('state', 'approved_waiting')
                ->update(['state' => 'deciding', 'updated_at' => now()]);
            if ($claimed === 1 && $this->run($row->refresh())['status'] !== 'approved_waiting') {
                $done++;
            }
        }

        return $done;
    }

    /** Ends approved actions that waited too long for the answerer as `unavailable`; called by the sweeper. */
    public function expireWaiting(int $limit = 50): int
    {
        $done = 0;
        $rows = AgentInbound::query()->where('state', 'approved_waiting')
            ->where(fn ($q) => $q->where('attempts', '>=', InboundRequests::WAIT_ATTEMPTS)->orWhere('waiting_since', '<', now()->subHours(InboundRequests::WAIT_HOURS))->orWhere('deadline_at', '<', now()))
            ->orderBy('id')->limit($limit)->get();
        foreach ($rows as $row) {
            $claimed = DB::table('agent_inbound')->where('id', $row->id)->where('state', 'approved_waiting')
                ->update(['state' => 'deciding', 'updated_at' => now()]);
            if ($claimed === 1) {
                $this->finish($row->refresh(), 'unavailable', null, 'approved');
                $done++;
            }
        }

        return $done;
    }

    private function run(AgentInbound $row): array
    {
        if ($this->pastDeadline($row)) {
            return $this->finish($row, 'rejected', RefusalReason::Expired, 'approved');
        }
        if ($this->registry->capability($row->capability) === null) {
            return $this->finish($row, 'unavailable', null, 'approved');
        }

        $row->update(['state' => 'running']);
        try {
            $result = $this->registry->invoke($row->capability, $this->inbound->argsFor($row), $this->inbound->callerFor($row), $row->corr_id);
        } catch (AnswererUnavailable) {
            $row->update(['state' => 'approved_waiting', 'attempts' => $row->attempts + 1, 'waiting_since' => $row->waiting_since ?? now()]);

            return ['status' => 'approved_waiting'];
        }
        if ($result->status === 'pending') {
            $row->update(['state' => 'running_async']);
            $this->audit->complete($row->sender, $row->corr_id, ['owner_decision' => 'approved', 'result' => 'running']);

            return ['status' => 'running'];
        }
        $status = in_array($result->status, ['done', 'failed', 'unavailable', 'rejected'], true) ? $result->status : 'failed';

        return $this->finish($row, $status, $result->reason, 'approved', $result->result ?? []);
    }

    /** Expires queued actions older than 7 days and those whose sender left the roster; called by the sweeper. */
    public function expire(): int
    {
        $count = 0;
        foreach ($this->pending() as $row) {
            $reason = match (true) {
                $row->created_at->lt(now()->subDays(self::EXPIRY_DAYS)), $this->pastDeadline($row) => RefusalReason::Expired,
                ! $this->roster->isMember($row->sender, $row->projectRef()) => RefusalReason::NotMember,
                default => null,
            };
            if ($reason !== null && $this->claim($row->sender, $row->corr_id) !== null) {
                $this->finish($row, 'rejected', $reason, null);
                $count++;
            }
        }

        return $count;
    }

    /**
     * After a crash: a decision not yet taken (`deciding`) goes back to the owner, a read being answered (`answering`)
     * back to the model queue, and an action that may have started or finished (`running`, `completing`) ends as
     * `failed`, never run twice.
     */
    public function recoverStuck(int $minutes = 10): int
    {
        $before = now()->subMinutes($minutes);
        $count = DB::table('agent_inbound')->where('state', 'deciding')->where('updated_at', '<', $before)
            ->update(['state' => 'pending_approval', 'updated_at' => now()]);
        $count += DB::table('agent_inbound')->where('state', 'answering')->where('updated_at', '<', $before)
            ->update(['state' => 'queued_model', 'updated_at' => now()]);
        foreach (AgentInbound::query()->whereIn('state', ['running', 'completing'])->where('updated_at', '<', $before)->get() as $row) {
            $this->finish($row, 'failed', null, 'approved', ['summary' => 'The action was interrupted.']);
            $count++;
        }

        return $count;
    }

    /** The asker stops waiting at the `deadline` it sent, so nothing may start or keep running past it. */
    private function pastDeadline(AgentInbound $row): bool
    {
        return $row->deadline_at !== null && $row->deadline_at->isPast();
    }

    /** Moves the row out of `pending_approval` atomically, so a double click runs the action once. */
    private function claim(string $sender, string $corrId): ?AgentInbound
    {
        $claimed = DB::table('agent_inbound')
            ->where('sender', $sender)
            ->where('corr_id', $corrId)
            ->where('state', 'pending_approval')
            ->update(['state' => 'deciding', 'updated_at' => now()]);

        return $claimed === 1
            ? AgentInbound::query()->where('sender', $sender)->where('corr_id', $corrId)->first()
            : null;
    }

    /** @param  array<string, mixed>  $result */
    private function finish(AgentInbound $row, string $status, ?RefusalReason $reason, ?string $ownerDecision, array $result = []): array
    {
        $summary = $result === [] ? '' : ResultFields::text($result, is_string($result['summary'] ?? null) ? 'summary' : 'text');
        $artifacts = ResultFields::artifacts($result);

        $row->update(['state' => $status, 'reason' => $reason?->value]);
        if ($row->thread_id !== null && ($thread = $this->threads->forSender($row->thread_id, $row->sender)) !== null) {
            $this->threads->setWaiting($thread, false);
            $this->inbound->releaseHeld($thread);
        }
        $this->audit->complete($row->sender, $row->corr_id, array_filter([
            'owner_decision' => $ownerDecision,
            'result' => $reason !== null ? $status.':'.$reason->value : $status,
            'summary' => mb_substr($summary, 0, 500),
            'tools' => ResultFields::strings($result, 'tools'),
            'cost' => ResultFields::cost($result),
        ], fn ($v) => $v !== null));
        $this->replies->send($row, AgentMessages::ACTION_RESULT, array_filter([
            'status' => $status,
            'reason' => $reason?->value,
            'summary' => mb_substr($summary, 0, AgentMessages::TEXT_MAX),
            'artifacts' => (object) $artifacts,
        ], fn ($v) => $v !== null));

        return array_filter(['status' => $status, 'reason' => $reason?->value]);
    }
}
