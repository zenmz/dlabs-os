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

    public function test_quip_get_bebas_efek_samping_dan_mengembalikan_null_saat_cache_kosong(): void
    {
        // GET murni read-only: tak memanggil AI dan tak menulis database (ADR-125).
        $mock = Mockery::mock(AiOneShotService::class);
        $mock->shouldNotReceive('prompt');
        $this->app->instance(AiOneShotService::class, $mock);

        $this->getJson(route('api.greeting.quip'))
            ->assertOk()
            ->assertJson(['quip' => null]);

        $this->assertNull(Setting::where('key', 'greeting_daily_quip')->value('value'));
    }

    public function test_quip_di_generate_via_post_lalu_di_cache_per_tanggal(): void
    {
        $this->fakeAi('Kopi soko Jowo, semangat soko Om!');

        $this->postJson(route('api.greeting.quip.refresh'))
            ->assertOk()
            ->assertJson(['quip' => 'Kopi soko Jowo, semangat soko Om!']);

        $cached = Setting::where('key', 'greeting_daily_quip')->value('value');
        $this->assertSame(Carbon::now()->toDateString(), $cached['date']);
        $this->assertSame('Kopi soko Jowo, semangat soko Om!', $cached['text']);
    }

    public function test_quip_pakai_cache_hari_ini_tanpa_generate_ulang(): void
    {
        Setting::updateOrCreate(
            ['key' => 'greeting_daily_quip'],
            ['value' => ['date' => Carbon::now()->toDateString(), 'text' => 'Pantun kemarin masih segar']]
        );

        // prompt() TAK boleh dipanggil kalau cache hari ini sudah ada.
        $mock = Mockery::mock(AiOneShotService::class);
        $mock->shouldNotReceive('prompt');
        $this->app->instance(AiOneShotService::class, $mock);

        $this->getJson(route('api.greeting.quip'))
            ->assertOk()
            ->assertJson(['quip' => 'Pantun kemarin masih segar']);
    }

    public function test_refresh_menimpa_cache(): void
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

    public function test_ai_mati_balas_null_dan_tidak_nge_cache(): void
    {
        $this->fakeAi(null);

        $this->getJson(route('api.greeting.quip'))
            ->assertOk()
            ->assertJson(['quip' => null]);

        $this->assertNull(Setting::where('key', 'greeting_daily_quip')->value('value'));
    }
}
