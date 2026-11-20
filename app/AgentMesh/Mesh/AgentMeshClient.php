<?php

namespace App\AgentMesh\Mesh;

use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentResult;
use App\Services\P2pService;
use Illuminate\Support\Str;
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

    /** @param  array<string, mixed>  $args */
    public function requestAction(string $peer, string $capability, ProjectRef $project, array $args = [], ?string $threadId = null): AgentResult
    {
        return $this->send('action', $peer, $capability, $project, [
            'thread_id' => $threadId,
            'capability' => $capability,
            'project_ref' => $project->toArray(),
            'args' => (object) $args,
        ], $threadId, null);
    }

    private function send(string $kind, string $peer, string $capability, ProjectRef $project, array $payload, ?string $threadId, ?int $turn, bool $checkCard = true): AgentResult
    {
        $corrId = (string) Str::uuid();
        $card = $checkCard ? $this->cards->find($peer, $capability) : null;
        $mode = $kind === 'ask' ? 'read' : 'action';
        if ($checkCard && ($card === null || $card['mode'] !== $mode)) {
            return AgentResult::unavailable($corrId);
        }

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
        ]);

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
}
