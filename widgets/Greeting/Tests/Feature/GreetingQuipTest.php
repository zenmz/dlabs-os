<?php

namespace App\Widgets\Greeting\Tests\Feature;

use App\Models\Setting;
use App\Services\AiOneShotService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Carbon;
use Mockery;
use Tests\TestCase;

class GreetingQuipTest extends TestCase
{
    use RefreshDatabase;

    private function fakeAi(?string $reply): void
    {
        $mock = Mockery::mock(AiOneShotService::class);
        $mock->shouldReceive('prompt')->andReturn($reply);
        $this->app->instance(AiOneShotService::class, $mock);
    }

    public function test_quip_get_has_no_side_effects_and_returns_null_on_empty_cache(): void
    {
        // GET is read-only: no AI call, no DB write
        $mock = Mockery::mock(AiOneShotService::class);
        $mock->shouldNotReceive('prompt');
        $this->app->instance(AiOneShotService::class, $mock);

        $this->getJson(route('api.greeting.quip'))
            ->assertOk()
            ->assertJson(['quip' => null]);

        $this->assertNull(Setting::where('key', 'greeting_daily_quip')->value('value'));
    }

    public function test_quip_is_generated_via_post_then_cached_per_date(): void
    {
        $this->fakeAi('Kopi soko Jowo, semangat soko Om!');

        $this->postJson(route('api.greeting.quip.refresh'))
            ->assertOk()
            ->assertJson(['quip' => 'Kopi soko Jowo, semangat soko Om!']);

        $cached = Setting::where('key', 'greeting_daily_quip')->value('value');
        $this->assertSame(Carbon::now()->toDateString(), $cached['date']);
        $this->assertSame('Kopi soko Jowo, semangat soko Om!', $cached['text']);
    }

    public function test_quip_uses_todays_cache_without_regenerating(): void
    {
        Setting::updateOrCreate(
            ['key' => 'greeting_daily_quip'],
            ['value' => ['date' => Carbon::now()->toDateString(), 'text' => 'Yesterday rhyme still fresh']]
        );

        // prompt() must not run when today's cache exists
        $mock = Mockery::mock(AiOneShotService::class);
        $mock->shouldNotReceive('prompt');
        $this->app->instance(AiOneShotService::class, $mock);

        $this->getJson(route('api.greeting.quip'))
            ->assertOk()
            ->assertJson(['quip' => 'Yesterday rhyme still fresh']);
    }

    public function test_refresh_overwrites_cache(): void
    {
        Setting::updateOrCreate(
            ['key' => 'greeting_daily_quip'],
            ['value' => ['date' => Carbon::now()->toDateString(), 'text' => 'Lawas']]
        );
        $this->fakeAi('Anyar tenan iki');

        $this->postJson(route('api.greeting.quip.refresh'))
            ->assertOk()
            ->assertJson(['quip' => 'Anyar tenan iki']);

        $cached = Setting::where('key', 'greeting_daily_quip')->value('value');
        $this->assertSame('Anyar tenan iki', $cached['text']);
    }

    public function test_ai_down_returns_null_and_does_not_cache(): void
    {
        $this->fakeAi(null);

        $this->getJson(route('api.greeting.quip'))
            ->assertOk()
            ->assertJson(['quip' => null]);

        $this->assertNull(Setting::where('key', 'greeting_daily_quip')->value('value'));
    }
}
