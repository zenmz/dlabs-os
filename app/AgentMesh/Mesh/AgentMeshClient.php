<?php

namespace App\AgentMesh\Mesh;

use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Capability;
use App\Services\P2pService;
use Illuminate\Database\UniqueConstraintViolationException;
use Illuminate\Support\Str;
use InvalidArgumentException;
use Throwable;

/** Asks a peer's agent; returns `pending` with a `corr_id` at once, the answer arrives as `AgentResultReceived`. */
class AgentMeshClient
{
    public function __construct(
        private P2pService $p2p,
        private PeerCards $cards,
    ) {}

    /** @param  array<string, mixed>  $args */
    public function ask(string $peer, string $capability, ProjectRef $project, string $question, array $args = [], ?string $threadId = null, ?int $turn = null): AgentResult
    {
        return $this->send('ask', $peer, $capability, $project, [
            'thread_id' => $threadId,
            'turn' => $turn,
            'capability' => $capability,
            'project_ref' => $project->toArray(),
            'question' => mb_substr($question, 0, AgentMessages::TEXT_MAX),
            'args' => (object) $args,
        ], $threadId, $turn);
    }

    /**
     * A participant asks the thread's opener back with `thread.ask`, which is on no card, so no card check.
     *
     * @param  array<string, mixed>  $args
     */
    public function askThreadOpener(string $opener, ProjectRef $project, string $question, array $args, string $threadId, int $turn): AgentResult
    {
        return $this->send('ask', $opener, 'thread.ask', $project, [
            'thread_id' => $threadId,
            'turn' => $turn,
            'capability' => 'thread.ask',
            'project_ref' => $project->toArray(),
            'question' => mb_substr($question, 0, AgentMessages::TEXT_MAX),
            'args' => (object) $args,
        ], $threadId, $turn, checkCard: false);
    }

    /**
     * `$corrId` lets a package store its own row under the id before the request goes out; it must match
     * `AgentMessages::CORR_ID_PATTERN` and never have been used for a request from this node.
     *
     * @param  array<string, mixed>  $args
     *
     * @throws InvalidArgumentException for a malformed or reused `$corrId`
     */
    public function requestAction(string $peer, string $capability, ProjectRef $project, array $args = [], ?string $threadId = null, ?string $corrId = null): AgentResult
    {
        if ($corrId !== null && (! preg_match(AgentMessages::CORR_ID_PATTERN, $corrId) || AgentOutbound::query()->whereKey($corrId)->exists())) {
            throw new InvalidArgumentException('corr_id must be 8-64 letters, digits, or dashes and not used before.');
        }

        $deadline = AgentMessages::actionDeadline($this->cards->find($peer, $capability)['async_max_minutes'] ?? Capability::defaultAsyncMinutes());

        return $this->send('action', $peer, $capability, $project, [
            'thread_id' => $threadId,
            'capability' => $capability,
            'project_ref' => $project->toArray(),
            'args' => (object) $args,
            'deadline' => $deadline->getTimestamp(),
        ], $threadId, null, corrId: $corrId, deadline: $deadline);
    }

    /**
     * Ends action requests still unanswered at their `deadline` (the same instant the responder stops at) as
     * `failed` / `expired`, marked `expired_locally`; called by the sweeper. A final answer from the peer that still
     * arrives replaces it once, so consumers can see `failed` and then the real outcome for the same corr_id.
     */
    public function expireOutbound(int $limit = 100): int
    {
        $count = 0;
        $rows = AgentOutbound::query()->where('kind', 'action')->whereNull('answered_at')->where('deadline_at', '<', now())
            ->orderBy('deadline_at')->limit($limit)->get();
        foreach ($rows as $row) {
            $claimed = AgentOutbound::query()->where('corr_id', $row->corr_id)->whereNull('answered_at')
                ->update(['status' => 'failed', 'reason' => RefusalReason::Expired->value, 'expired_locally' => true, 'answered_at' => now(), 'updated_at' => now()]);
            if ($claimed !== 1) {
                continue;
            }
            $count++;
            try {
                AgentResultReceived::dispatch($row->corr_id, 'failed', RefusalReason::Expired->value, [], $row->recipient);
            } catch (Throwable $e) {
                report($e);
            }
        }

        return $count;
    }

    private function send(string $kind, string $peer, string $capability, ProjectRef $project, array $payload, ?string $threadId, ?int $turn, bool $checkCard = true, ?string $corrId = null, ?\DateTimeInterface $deadline = null): AgentResult
    {
        $corrId ??= (string) Str::uuid();
        if ($this->isSelf($peer)) {
            return new AgentResult('failed', $corrId, ['summary' => 'That endpoint is this node; run the local capability instead.']);
        }
        $card = $checkCard ? $this->cards->find($peer, $capability) : null;
        $mode = $kind === 'ask' ? 'read' : 'action';
        if ($checkCard && ($card === null || $card['mode'] !== $mode)) {
            return AgentResult::unavailable($corrId);
        }

        try {
            AgentOutbound::create([
                'corr_id' => $corrId,
                'recipient' => $peer,
                'kind' => $kind,
                'capability' => $capability,
                'project_key' => $project->key(),
                'project_ref' => $project->toArray(),
                'thread_id' => $threadId,
                'turn' => $turn,
                'status' => 'pending',
                'deadline_at' => $deadline,
            ]);
        } catch (UniqueConstraintViolationException) {
            throw new InvalidArgumentException('That corr_id was already used.');
        }

        $payload = array_filter(['corr_id' => $corrId] + $payload, fn ($v) => $v !== null);
        $type = $kind === 'ask' ? AgentMessages::ASK : AgentMessages::ACTION_REQUEST;

        try {
            $this->p2p->mailboxSend($peer, AgentMessages::APP, $type, $kind.':'.$corrId, $payload);
        } catch (Throwable $e) {
            report($e);
            AgentOutbound::whereKey($corrId)->update(['status' => 'failed', 'answered_at' => now()]);

            return new AgentResult('failed', $corrId, ['summary' => 'The local P2P daemon did not accept the message.']);
        }

        return AgentResult::pending($corrId);
    }

    private function isSelf(string $peer): bool
    {
        try {
            return $peer === $this->p2p->endpointId();
        } catch (Throwable) {
            return false;
        }
    }
}
