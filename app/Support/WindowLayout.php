<?php

namespace App\Support;

use App\Events\WindowLayoutUpdated;
use App\Models\Setting;

/**
 * Helper kecil untuk Setting `window_layout` (posisi/ukuran window desktop —
 * dibuka plugin ATAU widget, mis. DCode, DWebEnv, System Monitor — disimpan
 * server-side). Beda dari WidgetLayout: value di sini full-replace (bukan
 * merge partial per key), karena browser selalu tahu state lengkap semua
 * window yang terbuka saat commit. Shape: {windows: [...], viewport?: {...}}.
 */
class WindowLayout
{
    public const SETTING_KEY = 'window_layout';

    /**
     * Buang semua window milik satu pluginSlug (mis. saat plugin/widget
     * di-uninstall) supaya tak jadi entry yatim di DB. Return true kalau ada
     * yang benar-benar dihapus.
     */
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

        // Tab lain yang sedang buka window plugin/widget yang baru dicopot ini perlu
        // ikut menutupnya juga — tanpa broadcast, window itu akan "menggantung" di
        // tab lain sampai reload manual.
        WindowLayoutUpdated::dispatch($setting->value, null);

        return true;
    }
}
