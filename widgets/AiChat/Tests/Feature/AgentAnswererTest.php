<?php

use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\Services\AiConfigService;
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

it('throws AnswererUnavailable when the daemon is unreachable or failing on its side', function (int $status) {
    Http::fake(['aichatd.test/*' => Http::response(['error' => 'down'], $status)]);

    aiChatAgentAsk();
})->with([503, 500, 404])->throws(AnswererUnavailable::class);

it('throws a plain failure for a CLI error, not AnswererUnavailable', function () {
    Http::fake(['aichatd.test/*' => Http::response(['error' => 'budget exceeded'], 422)]);

    expect(fn () => aiChatAgentAsk())->toThrow(RuntimeException::class)
        ->and(fn () => aiChatAgentAsk())->not->toThrow(AnswererUnavailable::class);
});

it('reports the contact budget as exhausted once the daily contact cost reaches the cap', function () {
    $budget = app(ContactBudget::class);
    expect($budget->exhausted())->toBeFalse();

    Cache::put(AiChatService::contactDailyCostCacheKey(), 99.0);
    expect($budget->exhausted())->toBeTrue();
});
