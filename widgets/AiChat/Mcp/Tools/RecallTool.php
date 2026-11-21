<?php

namespace App\Widgets\AiChat\Mcp\Tools;

use App\AgentMesh\Policy\Defaults;
use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Models\AiChatSession;
use App\Widgets\AiChat\Support\RecallQuery;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Collection;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

/** Searches old conversations across sessions in `ai_chat_messages`: SQL narrows candidates per token, PHP ranks them. */
#[IsReadOnly]
class RecallTool extends Tool
{
    protected string $name = 'recall';

    protected string $description = 'Search OLD conversations with the user by keyword (across all chat sessions, not just this one). Every word you send must appear in the same message, so send 2-3 topic keywords (not a long sentence); use "quotes" for exact phrases. Use when the user refers to something "we discussed yesterday/earlier" that is not in the current conversation.';

    private const LIMIT_DEFAULT = 5;

    private const LIMIT_MAX = 20;

    /** Max results from ONE session, so a long chat cannot eat the whole quota. */
    private const PER_SESSION_CAP = 2;

    /** Candidate rows pulled into PHP before ranking. */
    private const CANDIDATE_LIMIT = 200;

    public function schema(JsonSchema $schema): array
    {
        return [
            'query' => $schema->string()
                ->description('Keywords to search for in old messages. All words must appear in the same message; use "quotes" for exact phrases.')
                ->required(),
            'limit' => $schema->integer()
                ->description('Maximum number of results (default 5, max 20).'),
        ];
    }

    public function handle(Request $request): Response
    {
        $tokens = RecallQuery::tokens((string) $request->get('query'));

        if ($tokens === []) {
            return Response::text('Empty query — send at least one keyword (2 letters or more).');
        }

        $limit = max(1, min(self::LIMIT_MAX, (int) ($request->get('limit') ?: self::LIMIT_DEFAULT)));

        // All tokens must match (AND), so far-apart words in one message are found.
        $candidateRows = $this->candidates($tokens, strict: true);
        $loose = false;

        if ($candidateRows->isEmpty() && count($tokens) > 1) {
            // Loose fallback must be flagged, or the assistant would answer with unearned confidence.
            $candidateRows = $this->candidates($tokens, strict: false);
            $loose = true;
        }

        if ($candidateRows->isEmpty()) {
            return Response::text("No old conversation matches '".implode(' ', $tokens)."'.");
        }

        $now = time();
        $ranked = $candidateRows
            ->map(function (AiChatMessage $m) use ($tokens, $now) {
                $age = (int) floor(($now - strtotime((string) $m->created_at)) / 86400);
                $m->setAttribute('recall_score', RecallQuery::score((string) $m->content, (string) $m->role, $tokens, $age));

                return $m;
            })
            ->filter(fn (AiChatMessage $m) => $m->getAttribute('recall_score') > 0)
            ->sortByDesc(fn (AiChatMessage $m) => $m->getAttribute('recall_score'));

        // Selected one by one: the per-session cap and skipping messages already shown as a neighbour depend on each other.
        $selected = collect();
        $perSession = [];
        $covered = [];
        foreach ($ranked as $m) {
            if ($selected->count() >= $limit) {
                break;
            }
            if (in_array($m->id, $covered, true)) {
                continue;
            }
            $sessionId = (string) $m->session_id;
            if (($perSession[$sessionId] ?? 0) >= self::PER_SESSION_CAP) {
                continue;
            }

            $neighbour = $this->neighbour($m);
            $m->setRelation('recallNeighbour', $neighbour);
            $selected->push($m);
            $perSession[$sessionId] = ($perSession[$sessionId] ?? 0) + 1;
            $covered[] = $m->id;
            if ($neighbour !== null) {
                $covered[] = $neighbour->id;
            }
        }

        if ($selected->isEmpty()) {
            return Response::text("No old conversation matches '".implode(' ', $tokens)."'.");
        }

        // an old chat that held member data passes that text on to this one
        if (AiChatSession::query()->whereIn('id', $selected->pluck('session_id')->unique()->all())->whereNotNull('peer_data_at')->exists()) {
            Defaults::taint()->markTainted();
        }

        $block = $selected->map(fn (AiChatMessage $m) => $this->render($m, $tokens))->implode("\n\n");

        $head = $loose
            ? "No message contains ALL those words. These contain only some — treat them as a weak hint, not an answer:\n\n"
            : '';

        return Response::text($head.$block);
    }

    /**
     * @param  string[]  $tokens
     * @return Collection<int, AiChatMessage>
     */
    private function candidates(array $tokens, bool $strict): Collection
    {
        return AiChatMessage::query()
            // P2P contact transcripts are not chats with the user and their content is contact-controlled.
            ->where('session_id', 'not like', 'p2p-%')
            ->where(function (Builder $q) use ($tokens, $strict) {
                foreach ($tokens as $token) {
                    $strict
                        ? $q->where('content', 'like', '%'.$token.'%')
                        : $q->orWhere('content', 'like', '%'.$token.'%');
                }
            })
            ->latest('id')
            ->limit(self::CANDIDATE_LIMIT)
            ->get();
    }

    /**
     * One result block plus ONE neighbouring message of the same session for context.
     *
     * @param  string[]  $tokens
     */
    private function render(AiChatMessage $m, array $tokens): string
    {
        $speaker = $m->role === 'user' ? 'User' : 'Assistant';
        $time = (string) $m->created_at;
        $relative = $m->created_at?->diffForHumans() ?? '';

        $text = "[{$time} · {$relative} · session {$m->session_id} · {$speaker}]\n"
            .RecallQuery::snippet((string) $m->content, $tokens);

        // Neighbour was already fetched during selection.
        $neighbour = $m->relationLoaded('recallNeighbour') ? $m->getRelation('recallNeighbour') : $this->neighbour($m);
        if ($neighbour !== null) {
            $neighbourLabel = $neighbour->role === 'user' ? 'User' : 'Assistant';
            $direction = $neighbour->id < $m->id ? 'previous' : 'next';
            $text .= "\n  ↳ {$direction} ({$neighbourLabel}): ".RecallQuery::snippet((string) $neighbour->content, $tokens, 80);
        }

        return $text;
    }

    private function neighbour(AiChatMessage $m): ?AiChatMessage
    {
        $query = AiChatMessage::query()->where('session_id', $m->session_id);

        return $m->role === 'assistant'
            ? $query->where('id', '<', $m->id)->latest('id')->first()
            : $query->where('id', '>', $m->id)->oldest('id')->first();
    }
}
