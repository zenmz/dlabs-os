<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Services\LockService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class OnboardingTest extends TestCase
{
    use RefreshDatabase;

    public function test_complete_menyimpan_nama_dan_menandai_selesai(): void
    {
        $this->postJson(route('api.onboarding.complete'), [
            'displayName' => 'Dhuta',
            'workspaceName' => 'DLabsOS',
        ])->assertOk()->assertJson(['onboarded' => true]);

        $this->assertSame('Dhuta', Setting::where('key', 'user_display_name')->value('value'));
        $this->assertSame('DLabsOS', Setting::where('key', 'workspace_name')->value('value'));
        $this->assertTrue(Setting::where('key', 'onboarding_completed')->value('value'));
    }

    public function test_complete_dengan_pin_mengaktifkan_lock(): void
    {
        $this->postJson(route('api.onboarding.complete'), [
            'displayName' => 'Dhuta',
            'pin' => '123456',
        ])->assertOk();

        $this->assertTrue(app(LockService::class)->isEnabled());
        $this->assertTrue(app(LockService::class)->verify('123456'));
    }

    public function test_complete_tanpa_pin_tidak_mengaktifkan_lock(): void
    {
        $this->postJson(route('api.onboarding.complete'), ['displayName' => 'Dhuta'])->assertOk();

        $this->assertFalse(app(LockService::class)->isEnabled());
    }

    public function test_complete_menolak_pin_tidak_valid(): void
    {
        $this->postJson(route('api.onboarding.complete'), ['pin' => '12'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['pin']);
    }

    public function test_complete_idempoten(): void
    {
        $this->postJson(route('api.onboarding.complete'), ['displayName' => 'A'])->assertOk();
        $this->postJson(route('api.onboarding.complete'), ['displayName' => 'B'])->assertOk();

        $this->assertSame('B', Setting::where('key', 'user_display_name')->value('value'));
        $this->assertSame(1, Setting::where('key', 'onboarding_completed')->count());
    }
}
