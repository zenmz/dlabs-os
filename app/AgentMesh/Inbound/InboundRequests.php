<?php

namespace App\AgentMesh\Inbound;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Models\AgentThread;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\MeshRateLimits;
use App\AgentMesh\Policy\PolicyDecision;
use App\AgentMesh\Policy\PolicyRequest;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Threads\AgentThreads;
use App\AgentMesh\Threads\ThreadMaterials;
use Illuminate\Database\UniqueConstraintViolationException;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\DB;

/** Entry point for `agent.ask` and `agent.action_request` from peers: parse, decide, then answer, queue, or refuse. */
class InboundRequests
{
    public const RESERVED_ARG_PREFIX = '_';

    public const QUESTION_MAX = 4000;

    public const ARGS_MAX_BYTES = 64_000;

    /** A handler that keeps failing is answered `unavailable` after this many runs. */
    public const FAILED_ATTEMPTS = 3;

    /** A model read waiting for the answerer ends `unavailable` after this many tries or hours. */
    public const WAIT_ATTEMPTS = 60;

    public const WAIT_HOURS = 6;

    public const CLOCK_SKEW_SECONDS = 300;

    public function __construct(
        private AgentPolicy $policy,
        private AgentRegistry $registry,
        private AgentAuditLog $audit,
        private ReplySender $replies,
        private MeshRateLimits $limits,
        private AgentThreads $threads,
        private ThreadMaterials $materials,
    ) {}

    /** @param  array<string, mixed>  $frame  a `mailbox` frame with a verified `sender` */
    public function handle(array $frame): void
    {
        $type = $frame['msg_type'] ?? null;
        $sender = $frame['sender'] ?? null;
        if (! is_string($sender) || ! ProjectRef::isEndpointId($sender)) {
            return;
        }
        $kind = $type === AgentMessages::ASK ? 'ask' : 'action';
        $id = $frame['id'] ?? null;
        $messageId = is_string($id) && $id !== '' ? AgentMessages::APP.':'.$id : null;

        $raw = $frame['payload'] ?? null;
        $request = $this->parse($kind, is_string($raw) ? json_decode($raw, true) : null);
        if ($request === null) {
            $this->auditDrop($sender, $kind, 'malformed', $messageId);

            return;
        }

        if (! $this->policy->isKnown($sender)) {
            $this->auditDrop($sender, $kind, 'unknown_sender', $messageId, 'denied');

            return;
        }

        $existing = AgentInbound::query()->where('sender', $sender)->where('corr_id', $request['corr_id'])->first();
        if ($existing !== null) {
            $this->replies->resend($existing);

            return;
        }

        $early = $this->policy->preflight($sender);
        if ($early !== null) {
            $this->policy->auditRefusal([
                'sender' => $sender, 'kind' => $kind, 'project' => $request['project'], 'thread_id' => $request['thread_id'],
                'corr_id' => $request['corr_id'], 'message_id' => $messageId, 'capability' => $request['capability'],
                'decision' => $kind === 'ask' ? 'denied' : 'rejected', 'reason' => $early,
            ]);
            $this->replies->sendWithoutRow($sender, $kind === 'ask' ? AgentMessages::ANSWER : AgentMessages::ACTION_RESULT, $request['corr_id'],
                $kind === 'ask' ? ['status' => 'denied', 'reason' => $early->value, 'text' => ''] : ['status' => 'rejected', 'reason' => $early->value, 'summary' => '']);

            return;
        }

        // the asker has already given up: say so instead of dropping, after the block and rate checks so it is no free reply channel
        if ($request['expired']) {
            $this->policy->auditRefusal([
                'sender' => $sender, 'kind' => $kind, 'project' => $request['project'], 'thread_id' => $request['thread_id'],
                'corr_id' => $request['corr_id'], 'message_id' => $messageId, 'capability' => $request['capability'],
                'decision' => 'rejected', 'reason' => RefusalReason::Expired,
            ]);
            $this->replies->sendWithoutRow($sender, AgentMessages::ACTION_RESULT, $request['corr_id'], ['status' => 'rejected', 'reason' => RefusalReason::Expired->value, 'summary' => '']);

            return;
        }

        $verdict = 'answer';
        $thread = null;
        if ($request['thread_id'] !== null) {
            ['verdict' => $verdict, 'thread' => $thread] = $this->threads->admitTurn($sender, $request['thread_id'], $request['turn'], $request['project'], $kind);
            if (in_array($verdict, ['not_participant', 'wrong_project', 'stale_turn'], true)) {
                $this->auditDrop($sender, $kind, $verdict, $messageId, 'denied');

                return;
            }
            if ($verdict === 'no_thread') {
                $request['thread_id'] = null;
                $request['turn'] = null;
            }
            if ($verdict === 'held') {
                if ($this->policy->decideMember(new PolicyRequest($sender, $kind, $request['project'], $request['capability'])) !== null) {
                    $verdict = 'answer';
                } elseif (AgentInbound::query()->where('agent_thread_id', $thread->id)->where('sender', $sender)->where('state', 'held')->exists()) {
                    $this->auditDrop($sender, $kind, 'held_limit', $messageId, 'denied');

                    return;
                }
            }
        }
        if ($request['capability'] === AgentThreads::THREAD_ASK && ($request['thread_id'] === null || $kind !== 'ask')) {
            $this->auditDrop($sender, $kind, 'thread_ask_without_thread', $messageId);

            return;
        }

        try {
            $row = AgentInbound::create([
                'sender' => $sender,
                'corr_id' => $request['corr_id'],
                'kind' => $kind,
                'capability' => $request['capability'],
                'project_key' => $request['project']->key(),
                'project_ref' => $request['project']->toArray(),
                'thread_id' => $request['thread_id'],
                'agent_thread_id' => $request['thread_id'] !== null ? $thread?->id : null,
                'turn' => $request['turn'],
                'question' => $request['question'],
                'args' => $request['args'],
                'args_hash' => self::argsHash($request['args']),
                'deadline_at' => $request['deadline'] !== null ? Carbon::createFromTimestamp($request['deadline'], 'UTC') : null,
                'state' => $verdict === 'held' ? 'held' : 'received',
            ]);
        } catch (UniqueConstraintViolationException) {
            return;
        }

        if ($verdict === 'closed') {
            $this->replyClosed($row, null);

            return;
        }
        if ($verdict !== 'held') {
            $this->process($row, $messageId);
        }
    }

    /**
     * Answers one turn held while its thread waited for an approval; the sweeper releases the rest, so an
     * approval click never runs a batch of model reads. Caps are checked again first.
     */
    public function releaseHeld(AgentThread $thread): bool
    {
        $thread->refresh();
        if ($thread->state !== 'live') {
            return false;
        }
        if (($reason = $this->threads->capReason($thread)) !== null) {
            $this->threads->close($thread, $reason);

            return false;
        }

        $row = AgentInbound::query()->where('state', 'held')->where('agent_thread_id', $thread->id)->orderBy('id')->first();
        if ($row === null) {
            return false;
        }
        $claimed = DB::table('agent_inbound')->where('id', $row->id)->where('state', 'held')
            ->update(['state' => 'received', 'updated_at' => now()]);
        if ($claimed === 1) {
            $this->process($row->refresh(), null);
        }

        return $claimed === 1;
    }

    /** Sweeper step: one held turn per live thread, and every held turn of a closed thread answered `closed`. */
    public function sweepHeld(): int
    {
        $count = 0;
        $threadIds = AgentInbound::query()->where('state', 'held')->distinct()->pluck('agent_thread_id')->filter();
        foreach (AgentThread::query()->whereIn('id', $threadIds)->get() as $thread) {
            if ($thread->state === 'closed') {
                $count += $this->closeHeld($thread);
            } elseif ($this->releaseHeld($thread)) {
                $count++;
            }
        }

        return $count;
    }

    /** Answers every turn the thread still held with `closed` (reason only for `rate`/`budget`). */
    public function closeHeld(AgentThread $thread): int
    {
        $reason = RefusalReason::tryFrom((string) $thread->close_reason);
        $reason = in_array($reason, [RefusalReason::Rate, RefusalReason::Budget], true) ? $reason : null;
        $count = 0;
        foreach (AgentInbound::query()->where('state', 'held')->where('agent_thread_id', $thread->id)->get() as $row) {
            $claimed = DB::table('agent_inbound')->where('id', $row->id)->where('state', 'held')
                ->update(['state' => 'closed', 'updated_at' => now()]);
            if ($claimed === 1) {
                $this->replies->send($row->refresh(), AgentMessages::ANSWER, array_filter(
                    ['status' => 'closed', 'reason' => $reason?->value, 'text' => ''], fn ($v) => $v !== null));
                $count++;
            }
        }

        return $count;
    }

    private function process(AgentInbound $row, ?string $messageId): void
    {
        $sender = $row->sender;
        $kind = $row->kind;
        $request = [
            'project' => $row->projectRef(), 'capability' => $row->capability, 'args' => (array) $row->args,
            'thread_id' => $row->thread_id, 'corr_id' => $row->corr_id, 'question' => $row->question,
        ];

        $policyRequest = new PolicyRequest($sender, $kind, $request['project'], $request['capability'], $request['args'], $request['thread_id']);
        if ($request['capability'] === AgentThreads::THREAD_ASK) {
            $reason = $this->policy->decideMember($policyRequest);
            $decision = $reason === null ? PolicyDecision::allow() : PolicyDecision::refuse($reason);
        } else {
            $decision = $this->policy->decide($policyRequest);
        }

        $entry = [
            'sender' => $sender,
            'kind' => $kind,
            'project' => $request['project'],
            'thread_id' => $request['thread_id'],
            'corr_id' => $request['corr_id'],
            'message_id' => $messageId,
            'capability' => $request['capability'],
            'decision' => match ($decision->outcome) {
                'allow' => 'allowed',
                'queue' => 'queued',
                'unavailable' => 'unavailable',
                default => $kind === 'ask' ? 'denied' : 'rejected',
            },
            'reason' => $decision->reason,
        ];
        if ($decision->outcome === 'refuse') {
            $row->update(['question' => null, 'args' => []]);
            $this->policy->auditRefusal($entry);
        } else {
            $this->audit->record($entry + ['input' => $kind === 'ask' ? $request['question'] : $request['args']]);
        }

        $this->apply($row, $decision);
    }

    private function apply(AgentInbound $row, PolicyDecision $decision): void
    {
        $isAsk = $row->kind === 'ask';
        $type = $isAsk ? AgentMessages::ANSWER : AgentMessages::ACTION_RESULT;

        if ($decision->outcome === 'unavailable') {
            $row->update(['state' => 'unavailable']);
            $this->replies->send($row, $type, $isAsk ? ['status' => 'unavailable', 'text' => ''] : ['status' => 'unavailable', 'summary' => '']);

            return;
        }

        if ($decision->outcome === 'refuse' && $row->thread_id !== null
            && in_array($decision->reason, [RefusalReason::Rate, RefusalReason::Budget], true)) {
            $this->replyClosed($row, $decision->reason);

            return;
        }

        if ($decision->outcome === 'refuse') {
            $status = $isAsk ? 'denied' : 'rejected';
            $row->update(['state' => $status, 'reason' => $decision->reason->value]);
            $this->replies->send($row, $type, $isAsk
                ? ['status' => $status, 'reason' => $decision->reason->value, 'text' => '']
                : ['status' => $status, 'reason' => $decision->reason->value, 'summary' => '']);

            return;
        }

        $row->update(['repo_path' => $decision->repoPath]);

        if ($decision->outcome === 'queue') {
            $row->update(['state' => 'pending_approval']);
            if ($row->thread_id !== null && ($thread = $this->threads->forSender($row->thread_id, $row->sender)) !== null) {
                $this->threads->setWaiting($thread, true);
            }
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'pending_approval', 'text' => '']);

            return;
        }

        $this->answer($row);
    }

    /** Runs an allowed read; a model read waits in the queue while no answerer is bound or the daemon is down. */
    public function answer(AgentInbound $row): void
    {
        if ($row->capability === AgentThreads::THREAD_ASK) {
            $this->answerThreadAsk($row);

            return;
        }

        $capability = $this->registry->capability($row->capability);
        if ($capability === null) {
            $row->update(['state' => 'unavailable']);
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'unavailable', 'text' => '']);

            return;
        }

        if ($capability->model && ! app()->bound(IsolatedAnswerer::class)) {
            $row->update(['state' => 'queued_model', 'waiting_since' => $row->waiting_since ?? now()]);

            return;
        }
        if ($capability->model && $this->policy->budgetExhausted()) {
            if ($row->thread_id !== null) {
                $this->replyClosed($row, RefusalReason::Budget);

                return;
            }
            $row->update(['state' => 'denied', 'reason' => RefusalReason::Budget->value]);
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'denied', 'reason' => RefusalReason::Budget->value, 'text' => '']);

            return;
        }

        try {
            $result = $this->registry->invoke($row->capability, $this->argsFor($row), $this->callerFor($row), $row->corr_id, $row->question);
        } catch (AnswererUnavailable) {
            $row->update(['state' => 'queued_model', 'attempts' => $row->attempts + 1, 'waiting_since' => $row->waiting_since ?? now()]);

            return;
        }

        $this->finishRead($row, $result);
    }

    /** Retries model reads that waited for the answerer; called by the sweeper. */
    public function retryQueued(int $limit = 20): int
    {
        $done = 0;
        foreach (AgentInbound::query()->where('state', 'queued_model')->orderBy('id')->limit($limit)->get() as $row) {
            $claimed = DB::table('agent_inbound')->where('id', $row->id)->where('state', 'queued_model')
                ->update(['state' => 'answering', 'updated_at' => now()]);
            if ($claimed !== 1) {
                continue;
            }
            $this->answer($row->refresh());
            $done += $row->refresh()->state !== 'queued_model' ? 1 : 0;
        }

        return $done;
    }

    /** Ends model reads that waited too long for the answerer as `unavailable`; called by the sweeper. */
    public function expireWaiting(int $limit = 50): int
    {
        $done = 0;
        $rows = AgentInbound::query()->where('state', 'queued_model')
            ->where(fn ($q) => $q->where('attempts', '>=', self::WAIT_ATTEMPTS)->orWhere('waiting_since', '<', now()->subHours(self::WAIT_HOURS)))
            ->orderBy('id')->limit($limit)->get();
        foreach ($rows as $row) {
            $claimed = DB::table('agent_inbound')->where('id', $row->id)->where('state', 'queued_model')
                ->update(['state' => 'answering', 'updated_at' => now()]);
            if ($claimed === 1) {
                $this->finishRead($row->refresh(), AgentResult::unavailable($row->corr_id));
                $done++;
            }
        }

        return $done;
    }

    /** `thread.ask` is answered on the opener's node by the resolver of its materials, under the opener's budget. */
    private function answerThreadAsk(AgentInbound $row): void
    {
        $thread = $this->threads->forSender((string) $row->thread_id, $row->sender);
        $entry = $thread !== null && $thread->role === 'opener' ? $this->materials->entryFor($thread->materials_ref) : null;
        if ($entry === null) {
            $row->update(['state' => 'unavailable']);
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'unavailable', 'text' => '']);

            return;
        }

        $refusal = $this->policy->standing(new PolicyRequest($row->sender, 'ask', $row->projectRef(), AgentThreads::THREAD_ASK), 'read');
        if ($refusal === null && $entry['model'] && $this->policy->budgetExhausted()) {
            $refusal = RefusalReason::Budget;
        }
        if ($refusal !== null) {
            $refusal === RefusalReason::Budget
                ? $this->replyClosed($row, $refusal)
                : $this->refuseRead($row, $refusal);

            return;
        }

        try {
            $out = ($entry['resolver'])($thread, (string) $row->question);
        } catch (AnswererUnavailable) {
            $row->update(['state' => 'queued_model', 'attempts' => $row->attempts + 1, 'waiting_since' => $row->waiting_since ?? now()]);

            return;
        } catch (\Throwable $e) {
            report($e);
            $out = null;
        }

        $this->finishRead($row, is_array($out)
            ? new AgentResult('answered', $row->corr_id, $out)
            : new AgentResult('failed', $row->corr_id));
    }

    private function refuseRead(AgentInbound $row, RefusalReason $reason): void
    {
        $row->update(['state' => 'denied', 'reason' => $reason->value, 'question' => null, 'args' => []]);
        $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'denied', 'reason' => $reason->value, 'text' => '']);
    }

    private function replyClosed(AgentInbound $row, ?RefusalReason $reason): void
    {
        $row->update(['state' => 'closed', 'reason' => $reason?->value]);
        if ($reason !== null && $row->thread_id !== null
            && ($thread = $this->threads->forSender($row->thread_id, $row->sender)) !== null) {
            $this->threads->close($thread, $reason->value);
        }
        $this->replies->send($row, $row->kind === 'ask' ? AgentMessages::ANSWER : AgentMessages::ACTION_RESULT, array_filter([
            'status' => $row->kind === 'ask' ? 'closed' : 'rejected',
            'reason' => $reason?->value,
            $row->kind === 'ask' ? 'text' : 'summary' => '',
        ], fn ($v) => $v !== null));
    }

    private function finishRead(AgentInbound $row, AgentResult $result): void
    {
        $final = ($result->result['final'] ?? false) === true;
        if ($result->status === 'pending' || ($result->status === 'failed' && ! $final && $row->attempts + 1 < self::FAILED_ATTEMPTS)) {
            $row->update(['state' => 'queued_model', 'attempts' => $row->attempts + 1, 'waiting_since' => $row->waiting_since ?? now()]);

            return;
        }

        $status = in_array($result->status, ['answered', 'denied', 'unavailable'], true) ? $result->status : 'unavailable';
        $text = ResultFields::text($result->result);

        $row->update(['state' => $status, 'reason' => $result->reason?->value]);
        $this->audit->complete($row->sender, $row->corr_id, [
            'result' => $status,
            'summary' => mb_substr($text, 0, 500),
            'tools' => ResultFields::strings($result->result, 'tools'),
            'cost' => ResultFields::cost($result->result),
        ]);
        $modelFree = $this->registry->capability($row->capability)?->model === false;
        $this->replies->send($row, AgentMessages::ANSWER, array_filter([
            'status' => $status,
            'reason' => $result->reason?->value,
            'text' => $text,
            'sources' => ResultFields::strings($result->result, 'sources'),
            'data' => $modelFree && $status === 'answered' ? ResultFields::data($result->result) : null,
        ], fn ($v) => $v !== null));
        if ($row->thread_id !== null && $row->turn !== null && ($thread = $this->threads->forSender($row->thread_id, $row->sender)) !== null) {
            $this->threads->turnAnswered($thread, $row->turn, $row->sender, $row->capability, $status, $text);
        }
    }

    /** @return array<string, mixed> */
    public function argsFor(AgentInbound $row): array
    {
        $args = (array) $row->args;
        if ($row->kind === 'ask') {
            unset($args['repo']);
        }
        if ($row->repo_path !== null) {
            $args['_repo_path'] = $row->repo_path;
        }

        return $args;
    }

    public function callerFor(AgentInbound $row): Caller
    {
        return Caller::peer($row->sender, $row->projectRef(), $row->thread_id);
    }

    /** @param  array<string, mixed>  $args */
    public static function argsHash(array $args): string
    {
        $sorted = $args;
        ksort($sorted);

        return hash('sha256', (string) json_encode($sorted));
    }

    /**
     * A deadline must be a positive integer no later than the longest one an asker can send (plus clock skew);
     * anything else is malformed, and out-of-range values would not survive the datetime column.
     */
    private static function deadlineInRange(mixed $deadline): bool
    {
        if (! is_int($deadline)) {
            return false;
        }
        $max = now()->getTimestamp() + 86400 * ApprovalQueue::EXPIRY_DAYS + 60 * Capability::ASYNC_MAX_MINUTES
            + 3600 * (self::WAIT_HOURS + AgentMessages::DELIVERY_GRACE_HOURS) + self::CLOCK_SKEW_SECONDS;

        return $deadline >= 1 && $deadline <= $max;
    }

    private static function deadlinePassed(?int $deadline): bool
    {
        return $deadline !== null && $deadline < now()->getTimestamp() - self::CLOCK_SKEW_SECONDS;
    }

    /** @return array{corr_id: string, capability: string, project: ProjectRef, question: ?string, args: array, thread_id: ?string, turn: ?int, deadline: ?int, expired: bool}|null */
    private function parse(string $kind, mixed $data): ?array
    {
        if (! is_array($data)) {
            return null;
        }
        $corrId = $data['corr_id'] ?? null;
        $capability = $data['capability'] ?? null;
        $project = ProjectRef::tryFrom($data['project_ref'] ?? null);
        $question = $data['question'] ?? null;
        $args = $data['args'] ?? [];
        $threadId = $data['thread_id'] ?? null;
        $turn = $data['turn'] ?? null;
        $deadline = $kind === 'action' ? ($data['deadline'] ?? null) : null;

        if (! is_string($corrId) || ! preg_match(AgentMessages::CORR_ID_PATTERN, $corrId)
            || ! is_string($capability) || strlen($capability) > 128
            || $project === null || ! is_array($args)
            || ($threadId !== null && (! is_string($threadId) || ! preg_match('/^[A-Za-z0-9-]{8,64}$/', $threadId)))
            || ($turn !== null && (! is_int($turn) || $turn < 1))
            || ($deadline !== null && ! self::deadlineInRange($deadline))) {
            return null;
        }
        if ($kind === 'ask' && (! is_string($question) || ! mb_check_encoding($question, 'UTF-8'))) {
            return null;
        }
        if ($kind === 'ask' && $threadId !== null && $turn === null) {
            return null;
        }
        $encoded = json_encode($args);
        if ($encoded === false || strlen($encoded) > self::ARGS_MAX_BYTES) {
            return null;
        }
        $args = array_filter($args, fn ($key) => ! str_starts_with((string) $key, self::RESERVED_ARG_PREFIX), ARRAY_FILTER_USE_KEY);

        return [
            'corr_id' => $corrId,
            'capability' => $capability,
            'project' => $project,
            'question' => $kind === 'ask' ? mb_substr($question, 0, self::QUESTION_MAX) : null,
            'args' => $args,
            'thread_id' => $threadId,
            'turn' => $turn,
            'deadline' => $deadline,
            'expired' => self::deadlinePassed($deadline),
        ];
    }

    private function auditDrop(string $sender, string $kind, string $cause, ?string $messageId, string $decision = 'dropped'): void
    {
        if (! $this->limits->auditDrop($sender)) {
            return;
        }

        $this->audit->record([
            'sender' => $sender,
            'kind' => $kind,
            'decision' => $decision,
            'summary' => $cause,
            'message_id' => $messageId,
        ]);
    }
}
