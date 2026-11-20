<?php

namespace App\Support;

use App\Models\Setting;

/** Helpers for the dock settings: `dock_order` (icon order) and `dock_hidden` (slugs the user removed from the rail). */
class DockOrder
{
    public const SETTING_KEY = 'dock_order';

    public const HIDDEN_KEY = 'dock_hidden';

    /** Slugs that cannot be removed from the dock: DSystem renders outside the app list and is the only entry to system settings. */
    public const PINNED_SLUGS = ['dsystem'];

    /** Drops a slug from the dock order; true when something was removed. */
    public static function remove(string $slug): bool
    {
        return self::pruneSlug(self::SETTING_KEY, $slug);
    }

    /** Drops a slug from the hidden list, else a reinstalled plugin with the same slug would stay hidden. */
    public static function removeHidden(string $slug): bool
    {
        return self::pruneSlug(self::HIDDEN_KEY, $slug);
    }

    private static function pruneSlug(string $key, string $slug): bool
    {
        $setting = Setting::where('key', $key)->first();

        if (! $setting || ! is_array($setting->value) || ! in_array($slug, $setting->value, true)) {
            return false;
        }

        // Via the model instance so the array→JSON cast runs
        $setting->value = array_values(array_filter($setting->value, fn ($s) => $s !== $slug));
        $setting->save();

        return true;
    }
}
