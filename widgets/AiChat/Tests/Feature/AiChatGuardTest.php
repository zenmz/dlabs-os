<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Widgets\AiChat\Services\AiChatService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\RateLimiter;
use Tests\TestCase;

/**
 * Guard widget AI Chat (rate limit + cost cap). Keduanya menolak 429 SEBELUM
 * job di-dispatch, jadi test tak menyentuh Claude CLI / queue worker.
 *
 * RefreshDatabase: guard sekarang baca override dari tabel `settings` (lihat
 * AiChatService::guardConfig(), bisa diedit user lewat panel Pengaturan) —
 * bukan cuma config() lagi.
 */
class AiChatGuardTest extends TestCase
{
    use RefreshDatabase;

    public function test_menolak_429_saat_rate_limit_terlampaui(): void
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

    public function test_menolak_429_saat_cost_cap_harian_tercapai(): void
    {
        config(['ai-chat.daily_cost_cap' => 5.0]);
        Cache::put(AiChatService::dailyCostCacheKey(), 5.0, now()->endOfDay());

        $this->postJson(route('api.ai-chat.message', ['session' => 'sess-cost']), ['text' => 'halo'])
            ->assertStatus(429)
            ->assertJsonPath('message', fn ($m) => str_contains($m, 'harian'));
    }

    public function test_meloloskan_validasi_saat_di_bawah_semua_guard(): void
    {
        // text kosong → 422 (validasi jalan, guard tidak menghalangi request valid).
        $this->postJson(route('api.ai-chat.message', ['session' => 'sess-ok']), ['text' => ''])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['text']);
    }
}
