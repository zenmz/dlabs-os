<?php

use App\Events\WindowLayoutUpdated;
use App\Models\Setting;
use Illuminate\Database\Migrations\Migration;

/** Renames the `dchat-v2` slug to `dchat` in the `window_layout` and `dock_order` Settings, where slugs live as data. */
return new class extends Migration
{
    private const OLD = 'dchat-v2';

    private const NEW = 'dchat';

    public function up(): void
    {
        $this->renameInWindowLayout();
        $this->renameInDockOrder();
    }

    // Irreversible: the `dchat-v2` plugin no longer exists, so restoring the old slug would orphan windows again.
    public function down(): void {}

    private function renameInWindowLayout(): void
    {
        $setting = Setting::where('key', 'window_layout')->first();

        if (! $setting || ! is_array($setting->value) || empty($setting->value['windows'])) {
            return;
        }

        $value = $setting->value;
        $before = $value['windows'];

        $value['windows'] = array_map(function ($w) {
            if (($w['pluginSlug'] ?? null) === self::OLD) {
                $w['pluginSlug'] = self::NEW;
                // Window titles are stored as data; only the main window uses the manifest name, derived windows keep their own.
                if (($w['title'] ?? null) === 'DChat v2') {
                    $w['title'] = 'DChat';
                }
            }

            return $w;
        }, $before);

        if ($value['windows'] === $before) {
            return;
        }

        $setting->value = $value;
        $setting->save();

        // Open tabs rehydrate too, otherwise the broken window persists until a manual reload.
        WindowLayoutUpdated::dispatch($setting->value, null);
    }

    private function renameInDockOrder(): void
    {
        $setting = Setting::where('key', 'dock_order')->first();

        if (! $setting || ! is_array($setting->value)) {
            return;
        }

        $before = $setting->value;

        // Rename then dedupe: installs with both plugins end up with the same slug twice; first wins.
        $after = array_values(array_unique(array_map(
            fn ($slug) => $slug === self::OLD ? self::NEW : $slug,
            $before,
        )));

        if ($after === $before) {
            return;
        }

        $setting->value = $after;
        $setting->save();
    }
};
