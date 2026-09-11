<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Services\LockService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LockTest extends TestCase
{
    use RefreshDatabase;

    public function test_status_default_belum_aktif(): void
    {
        $this->getJson(route('api.lock.status'))
            ->assertOk()
            ->assertJson(['enabled' => false, 'idleMinutes' => 0]);
    }

    public function test_set_pin_pertama_kali_mengaktifkan_lock(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234'])
            ->assertOk()
            ->assertJson(['enabled' => true]);

        $this->getJson(route('api.lock.status'))->assertJson(['enabled' => true]);
    }

    public function test_hash_pin_tidak_pernah_bocor_ke_response(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234']);

        $status = $this->getJson(route('api.lock.status'))->getContent();

        $stored = Setting::where('key', LockService::PIN_KEY)->value('value');
        $this->assertStringNotContainsString($stored['hash'], $status);
        $this->assertStringNotContainsString('hash', $status);
    }

    public function test_pin_wajib_4_sampai_6_digit(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '12'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['pin']);

        $this->putJson(route('api.lock.pin.set'), ['pin' => 'abcd'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['pin']);
    }

    public function test_verify_benar_dan_salah(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '4321']);

        $this->postJson(route('api.lock.verify'), ['pin' => '4321'])
            ->assertOk()->assertJson(['ok' => true]);

        $this->postJson(route('api.lock.verify'), ['pin' => '0000'])
            ->assertOk()->assertJson(['ok' => false]);
    }

    public function test_ubah_pin_wajib_pin_lama_yang_benar(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1111']);

        // Tanpa/ salah PIN lama → ditolak.
        $this->putJson(route('api.lock.pin.set'), ['pin' => '2222', 'current' => '9999'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['current']);

        // Dengan PIN lama benar → berhasil.
        $this->putJson(route('api.lock.pin.set'), ['pin' => '2222', 'current' => '1111'])
            ->assertOk();

        $this->postJson(route('api.lock.verify'), ['pin' => '2222'])->assertJson(['ok' => true]);
    }

    public function test_disable_wajib_pin_lama(): void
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

    public function test_update_idle_minutes_tersimpan(): void
    {
        $this->putJson(route('api.lock.idle'), ['idleMinutes' => 5])
            ->assertOk()
            ->assertJson(['idleMinutes' => 5]);

        $this->getJson(route('api.lock.status'))->assertJson(['idleMinutes' => 5]);

        $this->putJson(route('api.lock.idle'), ['idleMinutes' => 999])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['idleMinutes']);
    }

    public function test_verify_di_throttle_setelah_8_percobaan_per_menit(): void
    {
        $this->putJson(route('api.lock.pin.set'), ['pin' => '1234']);

        for ($i = 0; $i < 8; $i++) {
            $this->postJson(route('api.lock.verify'), ['pin' => '0000'])->assertOk();
        }

        // Percobaan ke-9 dalam menit yang sama → 429 Too Many Requests.
        $this->postJson(route('api.lock.verify'), ['pin' => '0000'])->assertStatus(429);
    }
}
