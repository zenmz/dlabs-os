<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Services\LockService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LockTest extends TestCase
{
    use RefreshDatabase;

    public function test_default_status_is_inactive(): void
    {
        $this->getJson(route('api.lock.status'))
            ->assertOk()
            ->assertJson(['enabled' => false, 'idleMinutes' => 0]);
    }

    public function test_first_set_pin_enables_lock(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234'])
            ->assertOk()
            ->assertJson(['enabled' => true]);

        $this->getJson(route('api.lock.status'))->assertJson(['enabled' => true]);
    }

    public function test_pin_hash_never_leaks_into_response(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234']);

        $status = $this->getJson(route('api.lock.status'))->getContent();

        $stored = Setting::where('key', LockService::PIN_KEY)->value('value');
        $this->assertStringNotContainsString($stored['hash'], $status);
        $this->assertStringNotContainsString('hash', $status);
    }

    public function test_pin_must_be_4_to_6_digits(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '12'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['pin']);

        $this->putJson(route('api.lock.pin.set'), ['pin' => 'abcd'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['pin']);
    }

    public function test_verify_correct_and_wrong(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '4321']);

        $this->postJson(route('api.lock.verify'), ['pin' => '4321'])
            ->assertOk()->assertJson(['ok' => true]);

        $this->postJson(route('api.lock.verify'), ['pin' => '0000'])
            ->assertOk()->assertJson(['ok' => false]);
    }

    public function test_changing_pin_requires_correct_old_pin(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1111']);

        // without / with a wrong old PIN: rejected
        $this->putJson(route('api.lock.pin.set'), ['pin' => '2222', 'current' => '9999'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['current']);

        // with the correct old PIN: succeeds
        $this->putJson(route('api.lock.pin.set'), ['pin' => '2222', 'current' => '1111'])
            ->assertOk();

        $this->postJson(route('api.lock.verify'), ['pin' => '2222'])->assertJson(['ok' => true]);
    }

    public function test_disable_requires_old_pin(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234']);

        $this->deleteJson(route('api.lock.pin.disable'), ['current' => '0000'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['current']);

        $this->deleteJson(route('api.lock.pin.disable'), ['current' => '1234'])
            ->assertOk()
            ->assertJson(['enabled' => false]);

        $this->getJson(route('api.lock.status'))->assertJson(['enabled' => false]);
    }

    public function test_update_idle_minutes_is_stored(): void
    {
        $this->putJson(route('api.lock.idle'), ['idleMinutes' => 5])
            ->assertOk()
            ->assertJson(['idleMinutes' => 5]);

        $this->getJson(route('api.lock.status'))->assertJson(['idleMinutes' => 5]);

        $this->putJson(route('api.lock.idle'), ['idleMinutes' => 999])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['idleMinutes']);
    }

    public function test_verify_is_throttled_after_8_attempts_per_minute(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234']);

        for ($i = 0; $i < 8; $i++) {
            $this->postJson(route('api.lock.verify'), ['pin' => '0000'])->assertOk();
        }

        // 9th attempt within the same minute: 429 Too Many Requests
        $this->postJson(route('api.lock.verify'), ['pin' => '0000'])->assertStatus(429);
    }
}
