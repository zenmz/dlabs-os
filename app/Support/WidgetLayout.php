<?php

namespace App\Support;

use App\Models\Setting;

/**
 * Helper kecil untuk Setting `widget_layout` (posisi grid widget rail/overlay,
 * disimpan server-side). Kunci setting-nya sama dengan yang dipakai
 * WidgetLayoutController & MCP tool widget.* — dipusatkan di sini supaya
 * lifecycle widget (uninstall) bisa memangkas entry mati tanpa menduplikasi
 * logika. Value adalah map keyed "slug:id" -> {col, row}.
 */
class WidgetLayout
{
    public const SETTING_KEY = 'widget_layout';

    public const GRID_COLS = 24;

    public const GRID_ROWS = 14;

    private const RAIL_ROW_GAP = 1;

    private const OVERLAY_DEFAULTS = [
        'greeting' => ['col' => 1, 'row' => 0],
        'panel' => ['col' => 7, 'row' => 7],
    ];

    /**
     * Geometri LENGKAP (col,row,colSpan,rowSpan,kind) tiap surface rail/overlay
     * widget terpasang — gabungan Setting (override user) + default manifest.
     * Port PHP dari layoutFor() di resources/js/kernel/desktop/widgetLayoutStore.js
     * (baris 82-99) — kalau logic default berubah di salah satu sisi, sinkronkan manual.
     */
    public static function resolveAll(): array
    {
        $saved = Setting::where('key', self::SETTING_KEY)->value('value') ?? [];
        $result = [];

        foreach (glob(base_path('widgets/*/manifest.json')) as $manifestPath) {
            $manifest = json_decode(file_get_contents($manifestPath), true);
            if (! is_array($manifest) || empty($manifest['slug'])) {
                continue;
            }

            foreach ($manifest['surfaces'] ?? [] as $surface) {
                if (! in_array($surface['kind'] ?? null, ['rail', 'overlay'], true)) {
                    continue; // 'window' bukan bagian grid widget
                }

                $key = "{$manifest['slug']}:{$surface['id']}";
                $override = $saved[$key] ?? [];
                $grid = $surface['grid'] ?? [];

                $colSpan = $override['colSpan'] ?? $grid['colSpan'] ?? 1;
                $rowSpan = $override['rowSpan'] ?? $grid['rowSpan'] ?? 1;

                if (is_numeric($override['col'] ?? null) && is_numeric($override['row'] ?? null)) {
                    $col = (int) $override['col'];
                    $row = (int) $override['row'];
                } elseif ($surface['kind'] === 'rail') {
                    $col = self::GRID_COLS - $colSpan;
                    $row = (max(1, $surface['order'] ?? 1) - 1) * ($rowSpan + self::RAIL_ROW_GAP);
                } else {
                    $pos = self::OVERLAY_DEFAULTS[$surface['id']] ?? ['col' => 0, 'row' => 0];
                    [$col, $row] = [$pos['col'], $pos['row']];
                }

                // Surface rail/overlay tak wajib deklarasi 'title' di manifest (beda dari
                // surface kind 'window' yang wajib) — fallback ke id yang dirapikan supaya
                // konsumen (mis. DesktopAsciiRenderer) tak menampilkan key mentah "slug:id".
                $title = $surface['title'] ?? ucwords(str_replace(['-', '_'], ' ', (string) $surface['id']));

                $result[$key] = compact('col', 'row', 'colSpan', 'rowSpan', 'title') + ['kind' => $surface['kind']];
            }
        }

        return $result;
    }

    /**
     * Buang semua entry milik satu slug (mis. saat widget di-uninstall) supaya
     * tak jadi entry yatim di DB. Return true kalau ada yang benar-benar dihapus.
     */
    public static function remove(string $slug): bool
    {
        $setting = Setting::where('key', self::SETTING_KEY)->first();

        if (! $setting || ! is_array($setting->value)) {
            return false;
        }

        $prefix = "{$slug}:";
        $before = $setting->value;

        // Simpan lewat model instance (bukan query-builder update) supaya cast
        // array→JSON ikut jalan — sama seperti updateOrCreate di controller/tool.
        $setting->value = collect($setting->value)
            ->reject(fn ($pos, $key) => str_starts_with((string) $key, $prefix))
            ->all();

        if ($setting->value === $before) {
            return false;
        }

        $setting->save();

        return true;
    }
}
