<?php

namespace App\Support;

/**
 * Mirror PluginManager, tapi untuk paket WIDGET (surface desktop persisten).
 * Widget yang butuh dukungan server (route/service, mis. AiChat) menaruh backend
 * di widgets/{Nama}/{Nama}ServiceProvider.php — di-scan & di-register di sini.
 * Widget pure-frontend tak punya provider, jadi tak muncul di sini.
 *
 * Discovery frontend (daftar surface untuk rail/overlay/window) TIDAK di sini —
 * itu murni di sisi Svelte via import.meta.glob (lihat kernel/widgetLoader.js).
 */
class WidgetManager
{
    /**
     * @return array<int, class-string>
     */
    public function serviceProviderClasses(): array
    {
        $classes = [];

        foreach (glob(base_path('widgets/*'), GLOB_ONLYDIR) as $dir) {
            $name = basename($dir);
            $class = "App\\Widgets\\{$name}\\{$name}ServiceProvider";

            if (class_exists($class)) {
                $classes[] = $class;
            }
        }

        return $classes;
    }
}
