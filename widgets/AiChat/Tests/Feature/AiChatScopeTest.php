<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Services\AiConfigService;
use App\Support\AssistantScopeRegistry;
use App\Widgets\AiChat\Models\AiChatMessage;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

class AiChatScopeTest extends TestCase
{
    use RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        config(['services.aichatd.base' => 'http://aichatd.test']);
        Http::preventStrayRequests();
        Cache::flush();
        $this->partialMock(AiConfigService::class, fn ($m) => $m->shouldReceive('get')->andReturn([
            'enabled' => true,
            'providers' => ['claude' => ['default_model' => 'sonnet', 'models' => ['sonnet']]],
        ]));
        app(AssistantScopeRegistry::class)->register('demo', fn (array $ref) => ($ref['id'] ?? null) === 'p1' ? 'Project: Alpha (id p1)' : null);
    }

    public function test_an_unknown_provider_is_refused_before_the_daemon(): void
    {
        $this->postJson('/api/ai-chat/s1/message', ['text' => 'hi', 'scope' => ['provider' => 'nope', 'ref' => ['id' => 'p1']]])
            ->assertStatus(422);

        Http::assertNothingSent();
    }

    public function test_an_unknown_ref_is_refused_before_the_daemon(): void
    {
        $this->postJson('/api/ai-chat/s1/message', ['text' => 'hi', 'scope' => ['provider' => 'demo', 'ref' => ['id' => 'gone']]])
            ->assertStatus(422);

        Http::assertNothingSent();
    }

    public function test_the_turn_carries_the_scope_block_and_the_log_keeps_the_owner_text(): void
    {
        Http::fake([
            'aichatd.test/v1/models' => Http::response(['models' => []]),
            'aichatd.test/v1/sessions/*' => Http::response(['reply' => 'ok', 'cost_usd' => 0, 'usage' => []]),
        ]);

        $this->postJson('/api/ai-chat/s1/message', ['text' => 'what is late?', 'scope' => ['provider' => 'demo', 'ref' => ['id' => 'p1']]])
            ->assertOk()
            ->assertJsonPath('reply', 'ok');

        Http::assertSent(fn (Request $r) => str_contains($r->url(), '/messages')
            && str_contains($r['text'], 'Project: Alpha (id p1)')
            && str_ends_with($r['text'], "Owner message:\nwhat is late?"));
        $this->assertSame('what is late?', AiChatMessage::query()->where('role', 'user')->value('content'));
    }

    public function test_a_chat_without_scope_sends_the_text_as_is(): void
    {
        Http::fake([
            'aichatd.test/v1/models' => Http::response(['models' => []]),
            'aichatd.test/v1/sessions/*' => Http::response(['reply' => 'ok', 'cost_usd' => 0, 'usage' => []]),
        ]);

        $this->postJson('/api/ai-chat/s2/message', ['text' => 'hello'])->assertOk();

        Http::assertSent(fn (Request $r) => str_contains($r->url(), '/messages') && $r['text'] === 'hello');
    }
}
