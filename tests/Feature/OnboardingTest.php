<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Services\LockService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class OnboardingTest extends TestCase
{
    use RefreshDatabase;

    public function test_complete_stores_name_and_marks_done(): void
    {
        $this->postJson(route('api.onboarding.complete'), [
            'displayName' => 'Dhuta',
            'workspaceName' => 'DLabsOS',
        ])->assertOk()->assertJson(['onboarded' => true]);

        $this->assertSame('Dhuta', Setting::where('key', 'user_display_name')->value('value'));
        $this->assertSame('DLabsOS', Setting::where('key', 'workspace_name')->value('value'));
        $this->assertTrue(Setting::where('key', 'onboarding_completed')->value('value'));
    }

    public function test_complete_with_pin_enables_lock(): void
    {
        $this->postJson(route('api.onboarding.complete'), [
            'displayName' => 'Dhuta',
            'pin' => '123456',
        ])->assertOk();

        $this->assertTrue(app(LockService::class)->isEnabled());
        $this->assertTrue(app(LockService::class)->verify('123456'));
    }

    public function test_complete_without_pin_does_not_enable_lock(): void
    {
        $this->postJson(route('api.onboarding.complete'), ['displayName' => 'Dhuta'])->assertOk();

        $this->assertFalse(app(LockService::class)->isEnabled());
    }

    public function test_complete_rejects_invalid_pin(): void
    {
        $this->postJson(route('api.onboarding.complete'), ['pin' => '12'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['pin']);
    }

    public function test_complete_is_idempotent(): void
    {
        $this->postJson(route('api.onboarding.complete'), ['displayName' => 'A'])->assertOk();
        $this->postJson(route('api.onboarding.complete'), ['displayName' => 'B'])->assertOk();

        $this->assertSame('B', Setting::where('key', 'user_display_name')->value('value'));
        $this->assertSame(1, Setting::where('key', 'onboarding_completed')->count());
    }
}
