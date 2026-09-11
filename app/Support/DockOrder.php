<?php

namespace App\Support;

use App\Models\Setting;

/**
 * Helper kecil untuk Setting dock: `dock_order` (urutan ikon) & `dock_hidden`
 * (slug yang dicabut user dari rail). Kunci setting-nya sama dengan yang dipakai
 * DockOrderController — dipusatkan di sini supaya lifecycle plugin (uninstall)
 * bisa memangkas slug mati tanpa menduplikasi logika.
 */
class DockOrder
{
    public const SETTING_KEY = 'dock_order';

    public const HIDDEN_KEY = 'dock_hidden';

    /**
     * Slug yang tak boleh dicabut dari dock. DSystem (Pusat Sistem) dirender di luar
     * daftar app biasa, di bawah divider — mencabutnya menghilangkan satu-satunya
     * pintu masuk pengaturan sistem dari rail.
     */
    public const PINNED_SLUGS = ['dsystem'];

    /**
     * Buang satu slug dari urutan dock (mis. saat plugin di-uninstall) supaya tak
     * jadi slug yatim di DB. Return true kalau ada yang benar-benar dihapus.
     */
    public static function remove(string $slug): bool
    {
        return self::pruneSlug(self::SETTING_KEY, $slug);
    }

    /**
     * Buang satu slug dari daftar "dicabut dari dock". Tanpa ini, slug plugin yang
     * sudah di-uninstall tetap mengendap dan akan menyembunyikan plugin yang
     * kebetulan dipasang lagi dengan slug sama.
     */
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

        // Simpan lewat model instance (bukan query-builder update) supaya cast array→JSON
        // ikut jalan — sama seperti updateOrCreate di DockOrderController.
        $setting->value = array_values(array_filter($setting->value, fn ($s) => $s !== $slug));
        $setting->save();

        return true;
    }
}
