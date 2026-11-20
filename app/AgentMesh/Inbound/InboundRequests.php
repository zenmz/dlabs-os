<?php

namespace App\AgentMesh\Inbound;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Models\AgentInbound;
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
use Illuminate\Database\UniqueConstraintViolationException;
use Illuminate\Support\Facades\DB;

/** Entry point for `agent.ask` and `agent.action_request` from peers: parse, decide, then answer, queue, or refuse. */
class InboundRequests
{
    public const RESERVED_ARG_PREFIX = '_';

    public const QUESTION_MAX = 4000;

    public const ARGS_MAX_BYTES = 64_000;

    /** A handler that keeps failing is answered `unavailable` after this many runs. */
    public const FAILED_ATTEMPTS = 3;

    public function __construct(
        private AgentPolicy $policy,
        private AgentRegistry $registry,
        private AgentAuditLog $audit,
        private ReplySender $replies,
        private MeshRateLimits $limits,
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

        try {
            $row = AgentInbound::create([
                'sender' => $sender,
                'corr_id' => $request['corr_id'],
                'kind' => $kind,
                'capability' => $request['capability'],
                'project_key' => $request['project']->key(),
                'project_ref' => $request['project']->toArray(),
                'thread_id' => $request['thread_id'],
                'turn' => $request['turn'],
                'question' => $request['question'],
                'args' => $request['args'],
                'args_hash' => self::argsHash($request['args']),
                'state' => 'received',
            ]);
        } catch (UniqueConstraintViolationException) {
            return;
        }

        $policyRequest = new PolicyRequest($sender, $kind, $request['project'], $request['capability'], $request['args'], $request['thread_id']);
        $decision = $this->policy->decide($policyRequest);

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
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'pending_approval', 'text' => '']);

            return;
        }

        $this->answer($row);
    }

    /** Runs an allowed read; a model read waits in the queue while no answerer is bound or the daemon is down. */
    public function answer(AgentInbound $row): void
    {
        $capability = $this->registry->capability($row->capability);
        if ($capability === null) {
            $row->update(['state' => 'unavailable']);
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'unavailable', 'text' => '']);

            return;
        }

        if ($capability->model && ! app()->bound(IsolatedAnswerer::class)) {
            $row->update(['state' => 'queued_model']);

            return;
        }
        if ($capability->model && $this->policy->budgetExhausted()) {
            $row->update(['state' => 'denied', 'reason' => RefusalReason::Budget->value]);
            $this->replies->send($row, AgentMessages::ANSWER, ['status' => 'denied', 'reason' => RefusalReason::Budget->value, 'text' => '']);

            return;
        }

        try {
            $result = $this->registry->invoke($row->capability, $this->argsFor($row), $this->callerFor($row), $row->corr_id, $row->question);
        } catch (AnswererUnavailable) {
            $row->update(['state' => 'queued_model', 'attempts' => $row->attempts + 1]);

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

    private function finishRead(AgentInbound $row, AgentResult $result): void
    {
        if ($result->status === 'pending' || ($result->status === 'failed' && $row->attempts + 1 < self::FAILED_ATTEMPTS)) {
            $row->update(['state' => 'queued_model', 'attempts' => $row->attempts + 1]);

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
        $this->replies->send($row, AgentMessages::ANSWER, array_filter([
            'status' => $status,
            'reason' => $result->reason?->value,
            'text' => $text,
            'sources' => ResultFields::strings($result->result, 'sources'),
        ], fn ($v) => $v !== null));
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

    /** @return array{corr_id: string, capability: string, project: ProjectRef, question: ?string, args: array, thread_id: ?string, turn: ?int}|null */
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

        if (! is_string($corrId) || ! preg_match('/^[A-Za-z0-9-]{8,64}$/', $corrId)
            || ! is_string($capability) || strlen($capability) > 128
            || $project === null || ! is_array($args)
            || ($threadId !== null && (! is_string($threadId) || ! preg_match('/^[A-Za-z0-9-]{8,64}$/', $threadId)))
            || ($turn !== null && (! is_int($turn) || $turn < 1))) {
            return null;
        }
        if ($kind === 'ask' && (! is_string($question) || ! mb_check_encoding($question, 'UTF-8'))) {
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
