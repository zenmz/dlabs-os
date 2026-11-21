<?php

namespace App\Widgets\AiChat\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Support\AssistantScopeRegistry;
use App\Widgets\AiChat\Services\AgentTurnTaint;
use App\Widgets\AiChat\Services\AiChatService;
use App\Widgets\AiChat\Services\PeerReview;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\RateLimiter;
use Illuminate\Validation\Rule;
use Illuminate\Validation\ValidationException;
use Throwable;

class AiChatController extends Controller
{
    public function models(AiChatService $aiChat)
    {
        return response()->json($aiChat->models() + ['efforts' => AiChatService::EFFORT_LEVELS]);
    }

    public function commands(AiChatService $aiChat)
    {
        return response()->json(['commands' => $aiChat->listCommands()]);
    }

    public function memory(AiChatService $aiChat)
    {
        return response()->json(['content' => $aiChat->readMemory()]);
    }

    public function updateMemory(Request $request, AiChatService $aiChat)
    {
        // 'nullable': ConvertEmptyStringsToNull turns an emptied content into null, which 'string' would reject.
        $validated = $request->validate([
            'content' => ['nullable', 'string', 'max:100000'],
        ]);

        $aiChat->writeMemory((string) ($validated['content'] ?? ''));

        return response()->json(['content' => $aiChat->readMemory()]);
    }

    public function persona(AiChatService $aiChat)
    {
        return response()->json(['content' => $aiChat->readPersona()]);
    }

    public function updatePersona(Request $request, AiChatService $aiChat)
    {
        // 'nullable': same reason as updateMemory().
        $validated = $request->validate([
            'content' => ['nullable', 'string', 'max:8000'],
        ]);

        $aiChat->writePersona((string) ($validated['content'] ?? ''));

        return response()->json(['content' => $aiChat->readPersona()]);
    }

    public function peerReview(PeerReview $review)
    {
        return response()->json(['items' => $review->pending()]);
    }

    public function acceptPeerReview(PeerReview $review, string $id)
    {
        return $review->accept($id) ? response()->json(['ok' => true]) : response()->json(['message' => __('agent_mesh.review_gone')], 404);
    }

    public function discardPeerReview(PeerReview $review, string $id)
    {
        return $review->discard($id) ? response()->json(['ok' => true]) : response()->json(['message' => __('agent_mesh.review_gone')], 404);
    }

    /** What the panel shows for a session on load: whether the chat holds member data (no Write/Edit, sends to members confirmed). */
    public function sessionState(string $session)
    {
        return response()->json(['peer_data' => ! str_starts_with($session, 'p2p-') && AgentTurnTaint::sessionHasPeerData($session)]);
    }

    public function sendMessage(Request $request, string $session, AiChatService $aiChat)
    {
        // `p2p-*` sessions belong to the isolated contact path; resuming one here would grant it tools + memory.
        if (str_starts_with($session, 'p2p-')) {
            return response()->json(['message' => 'This session belongs to the P2P contact path and cannot be opened from AI Chat.'], 422);
        }

        $validated = $request->validate([
            'text' => ['required', 'string', 'max:8000'],
            'model' => ['nullable', 'string', 'max:100'],
            'effort' => ['nullable', 'string', Rule::in(AiChatService::EFFORT_LEVELS)],
            'scope' => ['nullable', 'array:provider,ref,focus'],
            'scope.provider' => ['required_with:scope', 'string', 'max:64'],
            'scope.ref' => ['required_with:scope', 'array'],
            'scope.focus' => ['nullable', 'array'],
        ]);

        // Per-session anti-flood guard; defaults from config/ai-chat.php, overridable in settings.
        $guard = $aiChat->guardConfig();
        $perMinute = (int) $guard['rate_per_minute'];
        if ($perMinute > 0 && RateLimiter::tooManyAttempts("ai-chat:{$session}", $perMinute)) {
            $seconds = RateLimiter::availableIn("ai-chat:{$session}");

            return response()->json([
                'message' => "Too many messages — wait {$seconds} seconds and try again.",
            ], 429);
        }

        $costCap = (float) $guard['daily_cost_cap'];
        if ($costCap > 0) {
            $spentToday = (float) Cache::get(AiChatService::dailyCostCacheKey(), 0);
            if ($spentToday >= $costCap) {
                return response()->json([
                    'message' => 'Daily AI cost limit ($'.number_format($costCap, 2).') reached — try again tomorrow.',
                ], 429);
            }
        }

        // the scope is the session's, fixed at its first scoped send; a request can only repeat it
        $requested = empty($validated['scope']) ? null : ['provider' => $validated['scope']['provider'], 'ref' => $validated['scope']['ref']];
        $scope = $aiChat->bindScope($session, $requested);
        if ($scope === false) {
            return response()->json(['message' => 'This chat belongs to another app or project. Start a new chat there.'], 422);
        }
        $scopeContext = null;
        if ($scope !== null) {
            $block = app(AssistantScopeRegistry::class)->context($scope['provider'], $scope['ref'], $validated['scope']['focus'] ?? []);
            if ($block === null) {
                return response()->json(['message' => 'The app this chat belongs to is not available, or the item it was opened for no longer exists.'], 422);
            }
            $aiChat->storeScope($session, $scope, $block['peer_content']);
            $scopeContext = $block['text'];
        }

        if ($perMinute > 0) {
            RateLimiter::hit("ai-chat:{$session}", 60);
        }

        // Manual catch: this route is outside `web` and fetch() may omit Accept: application/json.
        try {
            $result = $aiChat->sendMessage($session, $validated['text'], $aiChat->acceptedModel($validated['model'] ?? null), $validated['effort'] ?? null, $scopeContext);

            return response()->json($result);
        } catch (ValidationException $exception) {
            return response()->json([
                'message' => collect($exception->errors())->flatten()->first(),
            ], 422);
        } catch (Throwable $exception) {
            report($exception);

            return response()->json(['message' => 'An unexpected error occurred.'], 500);
        }
    }
}
