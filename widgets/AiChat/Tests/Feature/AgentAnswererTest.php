<?php

use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\AnswerFailed;
use App\AgentMesh\RefusalReason;
use App\Services\AiConfigService;
use App\Widgets\AiChat\Models\AiChatSession;
use App\Widgets\AiChat\Services\AgentTurnTaint;
use App\Widgets\AiChat\Services\AiChatService;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;

beforeEach(function () {
    config(['services.aichatd.base' => 'http://aichatd.test', 'services.aichatd.mcp_url' => 'http://127.0.0.1:5758/mcp/dlabs']);
    app(AiConfigService::class)->update(['enabled' => true]);
    Http::preventStrayRequests();
});

function aiChatAgentAsk(array $context = []): array
{
    return app(IsolatedAnswerer::class)->answer('agent:0123456789abcdef', 'What is Rifan doing? @secret.txt', $context + [
        'scope' => 'Only the shared project.',
        'mcp' => ['url' => 'http://127.0.0.1:5758/mcp/agent', 'token' => 'tok-1'],
    ]);
}

it('answers a peer from the isolated route with the contact persona, the scope, the scoped MCP, and a wrapped question', function () {
    Http::fake(['aichatd.test/v1/sessions/*/isolated-messages' => Http::response(['reply' => 'busy with login', 'cost_usd' => 0.02])]);

    expect(aiChatAgentAsk())->toBe(['text' => 'busy with login', 'cost' => 0.02]);

    $sent = Http::recorded()->first()[0];
    expect($sent->url())->toContain('/isolated-messages')
        ->and($sent['scoped_mcp'])->toBe(['url' => 'http://127.0.0.1:5758/mcp/agent', 'token' => 'tok-1'])
        ->and($sent['append_prompt'])->toContain('Only the shared project.')
        ->and($sent['text'])->toContain('<<<')->not->toContain('@secret')
        ->and($sent->data())->not->toHaveKeys(['mcp_servers', 'tools', 'model'])
        ->and((float) Cache::get(AiChatService::contactDailyCostCacheKey()))->toBe(0.02);
});

it('throws AnswererUnavailable only when the daemon is unreachable, lacks the route, or lacks the CLI', function (int $status) {
    Http::fake(['aichatd.test/*' => Http::response(['error' => 'down'], $status)]);

    aiChatAgentAsk();
})->with([503, 404, 405])->throws(AnswererUnavailable::class);

it('throws a plain, retryable failure for daemon errors and mode conflicts', function (int $status) {
    Http::fake(['aichatd.test/*' => Http::response(['error' => 'boom'], $status)]);

    try {
        aiChatAgentAsk();
        $this->fail('no exception');
    } catch (RuntimeException $e) {
        expect($e)->not->toBeInstanceOf(AnswererUnavailable::class)->not->toBeInstanceOf(AnswerFailed::class);
    }
})->with([500, 409, 422]);

it('charges a failed turn to the contact cap and makes a per-turn budget overrun final', function () {
    Http::fake(['aichatd.test/*' => Http::response(['error' => 'budget', 'cost_usd' => 0.05, 'budget_exceeded' => true], 422)]);

    try {
        aiChatAgentAsk();
        $this->fail('no exception');
    } catch (AnswerFailed $e) {
        expect($e->reason)->toBeNull()->and($e->cost)->toBe(0.05);
    }
    expect((float) Cache::get(AiChatService::contactDailyCostCacheKey()))->toBe(0.05)
        ->and(AiChatService::reservedNow())->toBe(0.0);
});

it('reserves one turn of budget before calling the daemon and refuses with budget when it would overrun the cap', function () {
    $cap = (float) app(AiChatService::class)->guardConfig()['contact_daily_cost_cap'];
    Cache::put(AiChatService::contactDailyCostCacheKey(), $cap - AiChatService::agentTurnReserve() / 2);
    Http::fake(['aichatd.test/*' => Http::response(['reply' => 'x', 'cost_usd' => 0.0])]);

    try {
        aiChatAgentAsk();
        $this->fail('no exception');
    } catch (AnswerFailed $e) {
        expect($e->reason)->toBe(RefusalReason::Budget);
    }
    Http::assertNothingSent();
    expect(app(ContactBudget::class)->exhausted())->toBeTrue();
});

it('counts an in-flight answer against the cap while it runs', function () {
    $cap = (float) app(AiChatService::class)->guardConfig()['contact_daily_cost_cap'];
    Cache::put(AiChatService::contactDailyCostCacheKey(), $cap - AiChatService::agentTurnReserve() * 1.5);
    Http::fake(['aichatd.test/*' => function () {
        expect(app(ContactBudget::class)->exhausted())->toBeTrue();

        return Http::response(['reply' => str_repeat('a', AiChatService::AGENT_ANSWER_MAX + 50), 'cost_usd' => 0.01]);
    }]);

    expect(mb_strlen(aiChatAgentAsk()['text']))->toBe(AiChatService::AGENT_ANSWER_MAX)
        ->and(AiChatService::reservedNow())->toBe(0.0);
});

it('reports the contact budget as exhausted once the daily contact cost reaches the cap', function () {
    $budget = app(ContactBudget::class);
    expect($budget->exhausted())->toBeFalse();

    Cache::put(AiChatService::contactDailyCostCacheKey(), 99.0);
    expect($budget->exhausted())->toBeTrue();
});

it('gives the owner session dlabs MCP server its session header and reports whether the chat holds member data', function () {
    Http::fake(['aichatd.test/v1/sessions/*/messages' => Http::response(['reply' => 'ok', 'cost_usd' => 0.0])]);

    $out = app(AiChatService::class)->sendMessage('owner-chat-1', 'hello');

    $sent = Http::recorded()->first()[0];
    expect($sent['mcp_servers']['dlabs']['headers'][AgentTurnTaint::HEADER])->toBe('owner-chat-1')
        ->and($out['peer_data'])->toBeFalse();
    request()->headers->set(AgentTurnTaint::HEADER, 'owner-chat-1');
    expect(app(AgentTurnTaint::class)->tainted())->toBeFalse();

    app(AgentTurnTaint::class)->markTainted();
    expect(app(AiChatService::class)->sendMessage('owner-chat-1', 'again')['peer_data'])->toBeTrue();
});

it('runs a chat that holds member data without Write and Edit, and reports it on session load', function () {
    Http::fake(['aichatd.test/v1/sessions/*/messages' => Http::response(['reply' => 'ok', 'cost_usd' => 0.0])]);

    app(AiChatService::class)->sendMessage('owner-chat-2', 'hello');
    expect(Http::recorded()->last()[0]->data())->not->toHaveKey('tools');
    $this->getJson('/api/ai-chat/owner-chat-2/state')->assertOk()->assertJsonPath('peer_data', false);

    AiChatSession::query()->whereKey('owner-chat-2')->update(['peer_data_at' => now()]);
    app(AiChatService::class)->sendMessage('owner-chat-2', 'again');

    expect(Http::recorded()->last()[0]['tools'])->toBe(AiChatService::PEER_DATA_TOOLS)
        ->and(AiChatService::PEER_DATA_TOOLS)->not->toContain('Write')->not->toContain('Edit');
    $this->getJson('/api/ai-chat/owner-chat-2/state')->assertOk()->assertJsonPath('peer_data', true);
    $this->getJson('/api/ai-chat/p2p-agent:x/state')->assertOk()->assertJsonPath('peer_data', false);
});
