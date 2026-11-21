<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Services\AiConfigService;
use App\Widgets\AiChat\Services\AiChatService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

class AiChatModelsTest extends TestCase
{
    use RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        config(['services.aichatd.base' => 'http://aichatd.test']);
        Http::preventStrayRequests();
        Cache::flush();
        $this->mock(AiConfigService::class, fn ($m) => $m->shouldReceive('get')->andReturn([
            'providers' => ['claude' => ['default_model' => 'sonnet', 'models' => ['sonnet', 'opus']]],
        ]));
    }

    private function fakeDaemon(array $models, int $status = 200): void
    {
        Http::fake(['aichatd.test/v1/models' => Http::response(['models' => $models], $status)]);
    }

    public function test_the_platform_list_wins_and_is_cached(): void
    {
        $this->fakeDaemon([
            ['id' => 'opus[1m]', 'name' => 'Opus', 'desc' => 'Opus 4.8', 'efforts' => ['low', 'max', 'bogus']],
            ['id' => 'haiku', 'name' => 'Haiku', 'desc' => 'Haiku 4.5', 'efforts' => []],
        ]);

        $menu = app(AiChatService::class)->models();

        $this->assertSame(['opus[1m]', 'haiku'], array_column($menu['models'], 'id'));
        $this->assertSame(['low', 'max'], $menu['models'][0]['efforts']);
        $this->assertSame('sonnet', $menu['default_model']);

        app(AiChatService::class)->models();
        Http::assertSentCount(1);
    }

    public function test_settings_models_are_the_fallback_and_a_down_daemon_is_not_asked_on_every_send(): void
    {
        $this->fakeDaemon([], 502);

        $menu = app(AiChatService::class)->models();

        $this->assertSame(['sonnet', 'opus'], array_column($menu['models'], 'id'));
        $this->assertSame('sonnet', $menu['models'][0]['name']);

        app(AiChatService::class)->models();
        app(AiChatService::class)->acceptedModel('opus');
        Http::assertSentCount(1);
    }

    public function test_the_default_model_needs_no_lookup(): void
    {
        $this->fakeDaemon([]);

        $this->assertSame('sonnet', app(AiChatService::class)->acceptedModel('sonnet'));
        Http::assertNothingSent();
    }

    public function test_a_model_no_longer_offered_becomes_the_default(): void
    {
        $this->fakeDaemon([['id' => 'haiku', 'name' => 'Haiku']]);
        $service = app(AiChatService::class);

        $this->assertSame('haiku', $service->acceptedModel('haiku'));
        $this->assertSame('sonnet', $service->acceptedModel('sonnet'));
        $this->assertNull($service->acceptedModel('opus-4-1'));
        $this->assertNull($service->acceptedModel(''));
    }

    public function test_the_models_route_returns_the_menu_with_the_default(): void
    {
        $this->fakeDaemon([['id' => 'haiku', 'name' => 'Haiku', 'desc' => 'Haiku 4.5', 'efforts' => []]]);

        $this->getJson('/api/ai-chat/models')
            ->assertOk()
            ->assertJsonPath('models.0.id', 'haiku')
            ->assertJsonPath('default_model', 'sonnet')
            ->assertJsonPath('efforts', AiChatService::EFFORT_LEVELS);
    }
}
