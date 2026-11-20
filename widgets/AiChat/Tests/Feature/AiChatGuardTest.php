<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Widgets\AiChat\Services\AiChatService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\RateLimiter;
use Tests\TestCase;

/** Both guards reject with 429 before any job is dispatched, so no Claude CLI or queue worker is touched. */
class AiChatGuardTest extends TestCase
{
    use RefreshDatabase;

    public function test_rejects_429_when_rate_limit_exceeded(): void
    {
        config(['ai-chat.rate_per_minute' => 12]);
        $session = 'sess-rate';

        for ($i = 0; $i < 12; $i++) {
            RateLimiter::hit("ai-chat:{$session}", 60);
        }

        $this->postJson(route('api.ai-chat.message', ['session' => $session]), ['text' => 'halo'])
            ->assertStatus(429)
            ->assertJsonStructure(['message']);
    }

    public function test_rejects_429_when_daily_cost_cap_reached(): void
    {
        config(['ai-chat.daily_cost_cap' => 5.0]);
        Cache::put(AiChatService::dailyCostCacheKey(), 5.0, now()->endOfDay());

        $this->postJson(route('api.ai-chat.message', ['session' => 'sess-cost']), ['text' => 'halo'])
            ->assertStatus(429)
            ->assertJsonPath('message', fn ($m) => str_contains($m, 'Daily'));
    }

    public function test_passes_through_to_validation_when_below_all_guards(): void
    {
        // Empty text → 422: validation runs, guards do not block a valid request.
        $this->postJson(route('api.ai-chat.message', ['session' => 'sess-ok']), ['text' => ''])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['text']);
    }
}
