<?php

namespace App\Support;

class PluginManager
{
    /**
     * Paket ber-`headless: true` sengaja dilewati: ia punya provider dan
     * command tapi tak punya window, jadi tak boleh muncul di dock.
     *
     * @return array<int, array{slug: string, name: string, description?: string, icon: string, width: int, height: int}>
     */
    public function all(): array
    {
        $manifests = [];

        foreach (glob(base_path('plugins/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (is_array($manifest) && isset($manifest['slug']) && ($manifest['headless'] ?? false) !== true) {
                $manifests[] = $manifest;
            }
        }

        return $manifests;
    }

    /**
     * @return array<int, class-string>
     */
    public function serviceProviderClasses(): array
    {
        $classes = [];

        foreach (glob(base_path('plugins/*'), GLOB_ONLYDIR) as $dir) {
            $name = basename($dir);
            $class = "App\\Plugins\\{$name}\\{$name}ServiceProvider";

            if (class_exists($class)) {
                $classes[] = $class;
            }
        }

        return $classes;
    }
}
