<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Services\AiConfigService;
use App\Support\AssistantScopeRegistry;
use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Models\AiChatSession;
use App\Widgets\AiChat\Services\AgentTurnTaint;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Client\Request;
use Illuminate\Http\Request as HttpRequest;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Str;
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
        app(AssistantScopeRegistry::class)->register('demo', fn (array $ref) => match ($ref['id'] ?? null) {
            'p1', 'p2' => 'Project: Alpha (id '.$ref['id'].')',
            'shared' => ['text' => 'Project: Shared', 'peer_content' => true],
            default => null,
        });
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

    private function fakeTurns(): void
    {
        Http::fake([
            'aichatd.test/v1/models' => Http::response(['models' => []]),
            'aichatd.test/v1/sessions/*' => Http::response(['reply' => 'ok', 'cost_usd' => 0, 'usage' => []]),
        ]);
    }

    public function test_the_scope_is_pinned_to_the_session_at_its_first_send(): void
    {
        $this->fakeTurns();
        $scope = ['provider' => 'demo', 'ref' => ['id' => 'p1']];

        $this->postJson('/api/ai-chat/s3/message', ['text' => 'one', 'scope' => $scope])->assertOk();
        $this->assertSame($scope, AiChatSession::find('s3')->scope);

        $this->postJson('/api/ai-chat/s3/message', ['text' => 'two', 'scope' => ['provider' => 'demo', 'ref' => ['id' => 'p2']]])->assertStatus(422);
        // a send without scope still gets the pinned one
        $this->postJson('/api/ai-chat/s3/message', ['text' => 'three'])->assertOk();
        Http::assertSent(fn (Request $r) => str_contains($r->url(), '/messages') && str_contains($r['text'], 'Project: Alpha (id p1)') && str_ends_with($r['text'], 'three'));
    }

    public function test_a_chat_that_already_ran_unscoped_cannot_take_a_scope(): void
    {
        $this->fakeTurns();
        $this->postJson('/api/ai-chat/s4/message', ['text' => 'plain'])->assertOk();

        $this->postJson('/api/ai-chat/s4/message', ['text' => 'x', 'scope' => ['provider' => 'demo', 'ref' => ['id' => 'p1']]])->assertStatus(422);
        $this->assertNull(AiChatSession::find('s4')->scope);
    }

    public function test_a_block_with_member_text_marks_the_chat_before_the_turn(): void
    {
        $this->fakeTurns();

        $this->postJson('/api/ai-chat/s5/message', ['text' => 'x', 'scope' => ['provider' => 'demo', 'ref' => ['id' => 'shared']]])
            ->assertOk()
            ->assertJsonPath('peer_data', true);

        $this->assertNotNull(AiChatSession::find('s5')->peer_data_at);
        Http::assertSent(fn (Request $r) => str_contains($r->url(), '/messages') && $r['tools'] === ['Read']);
    }

    public function test_the_registry_answers_the_scope_of_the_chat_behind_the_mcp_request(): void
    {
        AiChatSession::query()->create(['id' => 's6', 'claude_session_id' => (string) Str::uuid(), 'started' => true])->forceFill(['scope' => ['provider' => 'demo', 'ref' => ['id' => 'p1']]])->save();
        $request = HttpRequest::create('/mcp/dlabs', 'POST');
        $request->headers->set(AgentTurnTaint::HEADER, 's6');
        $this->app->instance('request', $request);

        $this->assertSame(['provider' => 'demo', 'ref' => ['id' => 'p1']], app(AssistantScopeRegistry::class)->current());

        $request->headers->set(AgentTurnTaint::HEADER, 'p2p-agent:x');
        $this->assertNull(app(AssistantScopeRegistry::class)->current());
    }

    public function test_a_chat_with_history_from_a_failed_turn_cannot_take_a_scope(): void
    {
        AiChatSession::query()->create(['id' => 's7', 'claude_session_id' => (string) Str::uuid(), 'started' => false, 'message_count' => 2]);

        $this->postJson('/api/ai-chat/s7/message', ['text' => 'x', 'scope' => ['provider' => 'demo', 'ref' => ['id' => 'p1']]])->assertStatus(422);
        Http::assertNothingSent();
    }
}
