<?php

namespace App\Support;

use App\Models\Setting;

/** Helpers for the `widget_layout` setting: a "slug:id" -> {col, row} map of rail/overlay grid positions. */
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

    /** Full geometry per installed rail/overlay surface (user override + manifest default); PHP port of layoutFor() in resources/js/kernel/desktop/widgetLayoutStore.js. */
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
                    continue;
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

                // Rail/overlay surfaces may omit "title"; fall back to a tidied id instead of the raw "slug:id"
                $title = $surface['title'] ?? ucwords(str_replace(['-', '_'], ' ', (string) $surface['id']));

                $result[$key] = compact('col', 'row', 'colSpan', 'rowSpan', 'title') + ['kind' => $surface['kind']];
            }
        }

        return $result;
    }

    /** Drops every entry of a slug; true when something was removed. */
    public static function remove(string $slug): bool
    {
        $setting = Setting::where('key', self::SETTING_KEY)->first();

        if (! $setting || ! is_array($setting->value)) {
            return false;
        }

        $prefix = "{$slug}:";
        $before = $setting->value;

        // Via the model instance so the array→JSON cast runs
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
