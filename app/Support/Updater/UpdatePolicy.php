<?php

namespace App\Support\Updater;

use App\Models\Setting;

/** Auto-update switch, read fresh from Setting on each call so turning it off applies at once; gates only the scheduled path, manual apply bypasses it. */
class UpdatePolicy
{
    private const SETTING_KEY = 'updater_auto';

    /** On by default: an unattended node should keep itself current. */
    public function autoEnabled(): bool
    {
        $stored = Setting::query()->where('key', self::SETTING_KEY)->value('value');

        return (bool) ($stored['auto'] ?? true);
    }

    public function setAutoEnabled(bool $enabled): void
    {
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => ['auto' => $enabled]]);
    }
}
