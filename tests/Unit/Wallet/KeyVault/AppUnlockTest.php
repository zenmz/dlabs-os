<?php

namespace Tests\Unit\Wallet\KeyVault;

use App\Wallet\KeyVault\AppUnlock;
use App\Wallet\KeyVault\AppUnlockState;
use PHPUnit\Framework\TestCase;

/**
 * State machine app unlock. Semuanya terhadap `$now` yang disuntikkan — tak ada
 * satu pun `sleep()`, karena test yang menunggu jam berjalan adalah test yang
 * cepat atau lambat berkedip.
 */
class AppUnlockTest extends TestCase
{
    public function test_mulai_terkunci(): void
    {
        $this->assertSame(AppUnlockState::Locked, AppUnlock::initial()->effectiveState(1_000));
    }

    public function test_pin_benar_membuka(): void
    {
        $state = AppUnlock::initial()->attempt(true, 1_000);

        $this->assertSame(AppUnlockState::Unlocked, $state->effectiveState(1_000));
        $this->assertSame(0, $state->failedAttempts);
    }

    public function test_idle_timeout_mengunci_tanpa_ada_yang_memanggil_apa_pun(): void
    {
        $state = AppUnlock::initial()->attempt(true, 1_000);

        // Yang dibaca adalah keadaan yang BERLAKU pada `$now`, bukan yang
        // terakhir disimpan — kalau `state` dibaca mentah, sesi yang ditinggal
        // semalam masih terbaca `unlocked` sampai ada yang kebetulan
        // menyentuhnya.
        $this->assertSame(AppUnlockState::Unlocked, $state->effectiveState(1_000 + 299));
        $this->assertSame(AppUnlockState::Locked, $state->effectiveState(1_000 + 300));
    }

    public function test_aktivitas_menggeser_tenggat_idle(): void
    {
        $state = AppUnlock::initial()->attempt(true, 1_000)->touch(1_200);

        $this->assertSame(AppUnlockState::Unlocked, $state->effectiveState(1_400));
    }

    public function test_lock_manual_atau_background(): void
    {
        $state = AppUnlock::initial()->attempt(true, 1_000)->lock();

        $this->assertSame(AppUnlockState::Locked, $state->effectiveState(1_000));
    }

    public function test_lima_kali_gagal_memicu_lockout_bukan_wipe(): void
    {
        $state = AppUnlock::initial();

        for ($i = 0; $i < 5; $i++) {
            $state = $state->attempt(false, 1_000);
        }

        $this->assertSame(AppUnlockState::Lockout, $state->effectiveState(1_000));
        $this->assertSame(30, $state->cooldownRemaining(1_000));
        $this->assertSame(AppUnlockState::Locked, $state->effectiveState(1_030), 'cooldown berakhir sendiri');
    }

    public function test_cooldown_menaik_tiap_blok_kegagalan(): void
    {
        $state = AppUnlock::initial();
        $terlihat = [];
        $now = 1_000;

        foreach (range(1, 5) as $blok) {
            for ($i = 0; $i < 5; $i++) {
                $state = $state->attempt(false, $now);
            }

            $terlihat[] = $state->cooldownRemaining($now);
            $now += $state->cooldownRemaining($now);
        }

        $this->assertSame(AppUnlock::COOLDOWN_LADDER, $terlihat);
    }

    public function test_percobaan_selama_lockout_tidak_memperpanjang(): void
    {
        $state = AppUnlock::initial();

        for ($i = 0; $i < 5; $i++) {
            $state = $state->attempt(false, 1_000);
        }

        $sebelum = $state->cooldownRemaining(1_005);
        $state = $state->attempt(false, 1_005)->attempt(false, 1_006);

        // Kalau menebak selama cooldown memperpanjangnya, penyerang bisa
        // mengunci holder dari wallet-nya sendiri hanya dengan terus menebak.
        $this->assertSame($sebelum, $state->cooldownRemaining(1_005));
    }

    public function test_pin_benar_setelah_cooldown_berakhir_membuka(): void
    {
        $state = AppUnlock::initial();

        for ($i = 0; $i < 5; $i++) {
            $state = $state->attempt(false, 1_000);
        }

        $state = $state->attempt(true, 1_030);
        $this->assertSame(AppUnlockState::Unlocked, $state->effectiveState(1_030));
    }
}
