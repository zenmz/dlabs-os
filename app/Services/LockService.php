<?php

namespace App\Services;

use App\Models\Setting;
use Illuminate\Support\Facades\Hash;

/**
 * Logika kunci layar (PIN) workspace — dipakai bersama oleh LockController
 * (pengaturan lock) & OnboardingController (set PIN pertama kali di wizard).
 *
 * PENTING (kejujuran keamanan): ini gerbang privasi/kenyamanan ala kunci-layar
 * macOS, BUKAN auth sungguhan. Workspace bind 127.0.0.1 (single-user, tanpa
 * middleware auth) — hash PIN di sini mencegah membuka desktop lewat browser,
 * tapi siapa pun yang bisa buka terminal / baca database/database.sqlite di
 * mesin ini tetap bisa lewat. API tidak digating. Lihat rencana lock screen.
 */
class LockService
{
    public const PIN_KEY = 'lock_pin';

    public const IDLE_KEY = 'lock_idle_minutes';

    public function isEnabled(): bool
    {
        return Setting::where('key', self::PIN_KEY)->value('value') !== null;
    }

    public function setPin(string $pin): void
    {
        // Simpan panjang PIN (bukan PIN-nya) supaya lock screen tahu berapa kotak
        // segmented yang harus ditampilkan — PIN boleh 4..6 digit.
        Setting::updateOrCreate(
            ['key' => self::PIN_KEY],
            ['value' => ['hash' => Hash::make($pin), 'length' => strlen($pin)]],
        );
    }

    public function pinLength(): int
    {
        $stored = Setting::where('key', self::PIN_KEY)->value('value');

        return is_array($stored) ? (int) ($stored['length'] ?? 6) : 6;
    }

    public function verify(string $pin): bool
    {
        $stored = Setting::where('key', self::PIN_KEY)->value('value');

        if (! is_array($stored) || empty($stored['hash'])) {
            return false;
        }

        return Hash::check($pin, $stored['hash']);
    }

    public function disable(): void
    {
        Setting::where('key', self::PIN_KEY)->delete();
    }

    public function idleMinutes(): int
    {
        return (int) (Setting::where('key', self::IDLE_KEY)->value('value') ?? 0);
    }

    public function setIdleMinutes(int $minutes): void
    {
        Setting::updateOrCreate(
            ['key' => self::IDLE_KEY],
            ['value' => max(0, $minutes)],
        );
    }
}
