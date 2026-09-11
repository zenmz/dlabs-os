<?php

namespace App\Support;

use App\Models\Setting;

/**
 * Helper Setting `desktop_icons` (pintasan app di area desktop). Sejajar dengan
 * DockOrder: dipusatkan supaya lifecycle plugin (uninstall) bisa memangkas
 * pintasan yatim tanpa menduplikasi logika.
 */
class DesktopIcons
{
    public const SETTING_KEY = 'desktop_icons';

    /**
     * Buang semua pintasan milik satu slug (mis. saat plugin di-uninstall).
     * Return true kalau ada yang benar-benar dihapus.
     */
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
