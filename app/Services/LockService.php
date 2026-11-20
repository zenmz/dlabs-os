<?php

namespace App\Services;

use App\Models\Setting;
use Illuminate\Support\Facades\Hash;

/**
 * Workspace screen-lock (PIN) logic. A privacy gate, not real auth: anyone with terminal or database access bypasses it.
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
        // Store the PIN length (not the PIN) so the lock screen knows how many boxes to show (4..6).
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
