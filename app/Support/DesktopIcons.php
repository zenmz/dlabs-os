<?php

namespace App\Support;

use App\Models\Setting;

/** Helpers for the `desktop_icons` setting (app shortcuts on the desktop), centralized like DockOrder so uninstall can prune orphans. */
class DesktopIcons
{
    public const SETTING_KEY = 'desktop_icons';

    /** Drops every shortcut of a slug; true when something was removed. */
    public static function remove(string $slug): bool
    {
        $setting = Setting::where('key', self::SETTING_KEY)->first();

        if (! $setting || ! is_array($setting->value)) {
            return false;
        }

        $kept = array_values(array_filter(
            $setting->value,
            fn ($item) => ! is_array($item) || ($item['slug'] ?? null) !== $slug
        ));

        if (count($kept) === count($setting->value)) {
            return false;
        }

        $setting->value = $kept;
        $setting->save();

        return true;
    }
}
