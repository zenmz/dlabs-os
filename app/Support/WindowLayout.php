<?php

namespace App\Support;

use App\Events\WindowLayoutUpdated;
use App\Models\Setting;

/** Helpers for the `window_layout` setting; unlike WidgetLayout the value is replaced whole, since the browser always commits the full window state. Shape: {windows: [...], viewport?: {...}}. */
class WindowLayout
{
    public const SETTING_KEY = 'window_layout';

    /** Drops every window of a pluginSlug; true when something was removed. */
    public static function remove(string $slug): bool
    {
        $setting = Setting::where('key', self::SETTING_KEY)->first();

        if (! $setting || ! is_array($setting->value) || empty($setting->value['windows'])) {
            return false;
        }

        $before = $setting->value['windows'];
        $windows = collect($before)->reject(fn ($w) => ($w['pluginSlug'] ?? null) === $slug)->values()->all();

        if ($windows === $before) {
            return false;
        }

        $setting->value = ['windows' => $windows] + $setting->value;
        $setting->save();

        // Other tabs must close the removed package's windows too
        WindowLayoutUpdated::dispatch($setting->value, null);

        return true;
    }
}
