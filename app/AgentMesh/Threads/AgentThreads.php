<?php

namespace App\AgentMesh\Threads;

use App\AgentMesh\Events\ThreadClosed;
use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Mesh\AgentMessages;
use App\AgentMesh\Models\AgentThread;
use App\AgentMesh\Policy\MeshRateLimits;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Roster\ProjectRoster;
use App\Services\P2pService;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use InvalidArgumentException;
use Throwable;

/** Multi-turn discussions: open, turns, waiting, caps, and close, on both the opener's and the participants' nodes. */
class AgentThreads
{
    public const THREAD_ASK = 'thread.ask';

    public const LIVE_PER_PEER = 3;

    public const MAX_TURNS_CAP = 100;

    public const MAX_WALL_CAP = 86400;

    public const CLOSE_REASONS = ['done', 'max_turns', 'max_wall', 'budget', 'rate', 'stopped', 'policy'];

    public function __construct(
        private P2pService $p2p,
        private AgentMeshClient $client,
        private ProjectRoster $roster,
        private MeshRateLimits $limits,
    ) {}

    /**
     * Opens a thread from this node and sends `agent.thread_open` to every participant endpoint.
     *
     * @param  list<string>  $participants  `agent@endpoint_id`
     * @param  array{max_turns: int, max_wall_s: int}  $caps
     */
    public function open(ProjectRef $project, array $participants, string $topic, array $caps, ?string $materialsRef = null): AgentThread
    {
        $self = $this->p2p->endpointId();
        $participants = $this->normalizeParticipants($participants);
        $caps = $this->normalizeCaps($caps);
        if ($participants === null || $caps === null || ! $this->roster->isMember($self, $project)) {
            throw new InvalidArgumentException('The thread needs valid participants, caps, and a shared project.');
        }

        $thread = AgentThread::create([
            'thread_id' => (string) Str::uuid(),
            'role' => 'opener',
            'opener' => $self,
            'project_key' => $project->key(),
            'project_ref' => $project->toArray(),
            'participants' => $participants,
            'topic' => mb_substr($topic, 0, 200),
            'max_turns' => $caps['max_turns'],
            'max_wall_s' => $caps['max_wall_s'],
            'materials_ref' => $materialsRef === null ? null : mb_substr($materialsRef, 0, 200),
            'state' => 'live',
        ]);

        $payload = array_filter([
            'thread_id' => $thread->thread_id,
            'project_ref' => $project->toArray(),
            'participants' => $participants,
            'topic' => $thread->topic,
            'caps' => $caps,
            'materials_ref' => $thread->materials_ref,
        ], fn ($v) => $v !== null);
        foreach (array_diff($thread->participantEndpoints(), [$self]) as $endpoint) {
            $this->send($endpoint, AgentMessages::THREAD_OPEN, 'thread_open:'.$thread->thread_id, $payload);
        }

        return $thread;
    }

    /** This node's own thread with that id. */
    public function opened(string $threadId): ?AgentThread
    {
        return AgentThread::query()->where('thread_id', $threadId)->where('role', 'opener')->first();
    }

    /** The thread with that id in which `$sender` may send turns to this node. */
    public function forSender(string $threadId, string $sender): ?AgentThread
    {
        $threads = AgentThread::query()->where('thread_id', $threadId)->get()
            ->sortBy(fn (AgentThread $t) => $t->opener === $sender ? 0 : 1);
        foreach ($threads as $thread) {
            if (in_array($sender, $thread->allowedSenders(), true)) {
                return $thread;
            }
        }

        return null;
    }

    /** Sends the next turn from the opener; refuses locally when the thread is closed or out of turns. */
    public function ask(string $threadId, string $peer, string $capability, string $question, array $args = []): AgentResult
    {
        $thread = $this->opened($threadId);
        if ($thread === null || $thread->state === 'closed') {
            return new AgentResult('closed', (string) Str::uuid());
        }
        if (($reason = $this->capReason($thread)) !== null) {
            $this->close($thread, $reason);

            return new AgentResult('closed', (string) Str::uuid());
        }

        $turn = $thread->turns + 1;
        $result = $this->client->ask($peer, $capability, $thread->projectRef(), $question, $args, $thread->thread_id, $turn);
        if ($result->status === 'pending') {
            $thread->update(['turns' => $turn, 'first_turn_at' => $thread->first_turn_at ?? now()]);
            $this->recordTurn($thread, $turn, $peer, 'out', $capability, 'pending', $question);
        }

        return $result;
    }

    /**
     * On a participant's node: asks the opener back with `thread.ask` in the thread with local id `$id`, with this
     * node's own rising turn number. Returns `pending` with the corr_id; the answer arrives as `AgentResultReceived`.
     * A waiting, closed, or capped thread answers `closed` locally.
     *
     * @param  array<string, mixed>  $args
     */
    public function askOpener(int $id, string $question, array $args = []): AgentResult
    {
        $thread = AgentThread::query()->find($id);
        if ($thread === null || $thread->role !== 'participant' || $thread->state !== 'live') {
            return new AgentResult('closed', (string) Str::uuid());
        }
        if (($reason = $this->capReason($thread)) !== null) {
            $this->close($thread, $reason);

            return new AgentResult('closed', (string) Str::uuid());
        }

        $turn = (int) DB::table('agent_thread_turns')->where('agent_thread_id', $thread->id)->where('direction', 'out')->max('turn') + 1;
        $result = $this->client->askThreadOpener($thread->opener, $thread->projectRef(), $question, $args, $thread->thread_id, $turn);
        if ($result->status === 'pending') {
            $this->recordTurn($thread, $turn, $thread->opener, 'out', self::THREAD_ASK, 'pending', $question);
        }

        return $result;
    }

    /**
     * Accepts `agent.thread_open` from a peer; the opener must be in the project roster and this node a participant.
     *
     * @return 'stored'|'malformed'|'not_member'|'not_participant'|'rate'|'duplicate'
     */
    public function receiveOpen(string $sender, mixed $data): string
    {
        if (! is_array($data)) {
            return 'malformed';
        }
        $threadId = $data['thread_id'] ?? null;
        $project = ProjectRef::tryFrom($data['project_ref'] ?? null);
        $participants = $this->normalizeParticipants($data['participants'] ?? null);
        $caps = $this->normalizeCaps($data['caps'] ?? null);
        $topic = $data['topic'] ?? '';
        $materials = $data['materials_ref'] ?? null;
        if (! is_string($threadId) || ! preg_match('/^[A-Za-z0-9-]{8,64}$/', $threadId) || $project === null
            || $participants === null || $caps === null || ! is_string($topic) || ! mb_check_encoding($topic, 'UTF-8')
            || ($materials !== null && (! is_string($materials) || strlen($materials) > 200))) {
            return 'malformed';
        }
        if (! $this->limits->minute($sender)) {
            return 'rate';
        }

        $self = $this->p2p->endpointId();
        if (AgentThread::query()->where('opener', $sender)->where('thread_id', $threadId)->exists()) {
            return 'duplicate';
        }
        if (! $this->roster->isMember($sender, $project) || ! $this->roster->isMember($self, $project)) {
            return 'not_member';
        }
        $endpoints = array_map(fn ($p) => substr($p, strrpos($p, '@') + 1), $participants);
        if (! in_array($self, $endpoints, true)) {
            return 'not_participant';
        }

        $thread = AgentThread::create([
            'thread_id' => $threadId,
            'role' => 'participant',
            'opener' => $sender,
            'project_key' => $project->key(),
            'project_ref' => $project->toArray(),
            'participants' => $participants,
            'topic' => mb_substr($topic, 0, 200),
            'max_turns' => $caps['max_turns'],
            'max_wall_s' => $caps['max_wall_s'],
            'materials_ref' => $materials,
            'state' => 'live',
        ]);

        if ($this->activeFrom($sender) > self::LIVE_PER_PEER) {
            $this->close($thread, 'rate');

            return 'rate';
        }

        return 'stored';
    }

    /**
     * Decides whether a turn may be answered in its thread; `held` means the thread waits for an approval and
     * the turn is answered once it is live again.
     *
     * @return array{verdict: 'answer'|'held'|'closed'|'no_thread'|'not_participant'|'wrong_project'|'stale_turn', thread: ?AgentThread}
     */
    public function admitTurn(string $sender, string $threadId, ?int $turn, ProjectRef $project, string $kind = 'ask'): array
    {
        if (! AgentThread::query()->where('thread_id', $threadId)->exists()) {
            return ['verdict' => 'no_thread', 'thread' => null];
        }
        $thread = $this->forSender($threadId, $sender);
        if ($thread === null) {
            return ['verdict' => 'not_participant', 'thread' => null];
        }
        if ($thread->project_key !== $project->key()) {
            return ['verdict' => 'wrong_project', 'thread' => $thread];
        }
        if ($kind === 'ask' && $turn !== null && $turn <= $this->lastTurnFrom($thread, $sender)) {
            return ['verdict' => 'stale_turn', 'thread' => $thread];
        }
        if ($thread->state === 'closed') {
            return ['verdict' => 'closed', 'thread' => $thread];
        }

        if ($thread->role === 'participant') {
            if (($reason = $this->capReason($thread)) !== null) {
                $this->close($thread, $reason);

                return ['verdict' => 'closed', 'thread' => $thread->refresh()];
            }
            if ($thread->state === 'waiting' && $kind === 'ask') {
                return ['verdict' => 'held', 'thread' => $thread];
            }
            $thread->update(['first_turn_at' => $thread->first_turn_at ?? now()]);
        }

        return ['verdict' => 'answer', 'thread' => $thread];
    }

    /** Counts an answered turn and closes a participant's thread once it used its last turn. */
    public function turnAnswered(AgentThread $thread, int $turn, string $sender, string $capability, string $status, string $text): void
    {
        $this->recordTurn($thread, $turn, $sender, 'in', $capability, $status, $text);
        if ($thread->role !== 'participant') {
            return;
        }

        $thread->refresh()->update(['turns' => $thread->turns + 1]);
        if ($thread->turns >= $thread->max_turns) {
            $this->close($thread, 'max_turns');
        }
    }

    /** One more (or one fewer) action of this thread waits for the owner; the thread is `waiting` while any does. */
    public function setWaiting(AgentThread $thread, bool $waiting): void
    {
        DB::transaction(function () use ($thread, $waiting) {
            $row = AgentThread::query()->lockForUpdate()->find($thread->id);
            if ($row === null) {
                return;
            }
            $pending = max(0, $row->pending_actions + ($waiting ? 1 : -1));
            $changes = ['pending_actions' => $pending];
            if ($row->state !== 'closed' && $pending > 0 && $row->state !== 'waiting') {
                $changes += ['state' => 'waiting', 'waiting_since' => now()];
            } elseif ($row->state === 'waiting' && $pending === 0) {
                $waited = $row->waiting_since !== null ? (int) $row->waiting_since->diffInSeconds(now()) : 0;
                $changes += ['state' => 'live', 'waiting_since' => null, 'waited_seconds' => $row->waited_seconds + $waited];
            }
            $row->update($changes);
        }, 5);
    }

    /** Closes locally and tells the other side; `stopped` is the owner's stop button. */
    public function close(AgentThread $thread, string $reason): void
    {
        if (! in_array($reason, self::CLOSE_REASONS, true) || $thread->state === 'closed') {
            return;
        }
        $thread->update(['state' => 'closed', 'close_reason' => $reason, 'waiting_since' => null]);
        $this->closed($thread);

        $self = $this->selfId();
        $recipients = $thread->role === 'opener'
            ? $thread->participantEndpoints()
            : array_merge([$thread->opener], $thread->participantEndpoints());
        foreach (array_diff(array_unique($recipients), [$self]) as $endpoint) {
            $this->send($endpoint, AgentMessages::THREAD_CLOSE, 'thread_close:'.$thread->thread_id, [
                'thread_id' => $thread->thread_id,
                'reason' => $reason,
            ]);
        }
    }

    public function stop(int $id): bool
    {
        $thread = AgentThread::query()->find($id);
        if ($thread === null || $thread->state === 'closed') {
            return false;
        }
        $this->close($thread, 'stopped');

        return true;
    }

    /** @return 'closed'|'ignored' */
    public function receiveClose(string $sender, mixed $data): string
    {
        $threadId = is_array($data) ? ($data['thread_id'] ?? null) : null;
        $reason = is_array($data) ? ($data['reason'] ?? null) : null;
        if (! is_string($threadId) || ! in_array($reason, self::CLOSE_REASONS, true)) {
            return 'ignored';
        }
        $thread = $this->forSender($threadId, $sender) ?? AgentThread::query()
            ->where('thread_id', $threadId)->where('opener', $sender)->first();
        if ($thread === null || $thread->state === 'closed') {
            return 'ignored';
        }
        $thread->update(['state' => 'closed', 'close_reason' => $reason, 'waiting_since' => null]);
        $this->closed($thread);

        return 'closed';
    }

    /** Closes threads past their wall clock; called by the sweeper. */
    public function closeExpired(): int
    {
        $closed = 0;
        foreach (AgentThread::query()->where('role', 'participant')->where('state', 'live')->whereNotNull('first_turn_at')->get() as $thread) {
            if ($thread->wallSeconds() > $thread->max_wall_s) {
                $this->close($thread, 'max_wall');
                $closed++;
            }
        }

        return $closed;
    }

    public function recordTurn(AgentThread $thread, int $turn, string $sender, string $direction, ?string $capability, string $status, ?string $text): void
    {
        DB::table('agent_thread_turns')->upsert([[
            'agent_thread_id' => $thread->id,
            'turn' => $turn,
            'sender' => $sender,
            'direction' => $direction,
            'capability' => $capability,
            'status' => $status,
            'text' => $text === null ? null : mb_substr($text, 0, AgentMessages::TEXT_MAX),
            'created_at' => now(),
        ]], ['agent_thread_id', 'turn', 'sender', 'direction'], ['status', 'text']);
    }

    private function closed(AgentThread $thread): void
    {
        try {
            ThreadClosed::dispatch($thread);
        } catch (Throwable $e) {
            report($e);
        }
    }

    /** Participant threads from this opener that count against the live limit: live, or waiting with a turn held. */
    private function activeFrom(string $opener): int
    {
        return AgentThread::query()->where('role', 'participant')->where('opener', $opener)
            ->where(fn ($q) => $q->where('state', 'live')->orWhere(fn ($w) => $w->where('state', 'waiting')
                ->whereExists(fn ($e) => $e->selectRaw('1')->from('agent_inbound')
                    ->whereColumn('agent_inbound.agent_thread_id', 'agent_threads.id')->where('agent_inbound.state', 'held'))))
            ->count();
    }

    private function lastTurnFrom(AgentThread $thread, string $sender): int
    {
        return (int) DB::table('agent_inbound')->where('sender', $sender)->where('agent_thread_id', $thread->id)->max('turn');
    }

    public function capReason(AgentThread $thread): ?string
    {
        if ($thread->turns + 1 > $thread->max_turns) {
            return 'max_turns';
        }

        return $thread->first_turn_at !== null && $thread->wallSeconds() > $thread->max_wall_s ? 'max_wall' : null;
    }

    /** @return list<string>|null */
    private function normalizeParticipants(mixed $participants): ?array
    {
        if (! is_array($participants) || ! array_is_list($participants) || $participants === [] || count($participants) > 16) {
            return null;
        }
        foreach ($participants as $p) {
            if (! is_string($p) || ! preg_match('/^[a-z0-9][a-z0-9_-]{0,63}@[0-9a-f]{64}$/', $p)) {
                return null;
            }
        }

        return array_values(array_unique($participants));
    }

    /** @return array{max_turns: int, max_wall_s: int}|null */
    private function normalizeCaps(mixed $caps): ?array
    {
        $turns = is_array($caps) ? ($caps['max_turns'] ?? null) : null;
        $wall = is_array($caps) ? ($caps['max_wall_s'] ?? null) : null;
        if (! is_int($turns) || $turns < 1 || $turns > self::MAX_TURNS_CAP || ! is_int($wall) || $wall < 1 || $wall > self::MAX_WALL_CAP) {
            return null;
        }

        return ['max_turns' => $turns, 'max_wall_s' => $wall];
    }

    private function send(string $endpoint, string $type, string $id, array $payload): void
    {
        try {
            $this->p2p->mailboxSend($endpoint, AgentMessages::APP, $type, $id, $payload);
        } catch (Throwable $e) {
            report($e);
        }
    }

    private function selfId(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }
}
