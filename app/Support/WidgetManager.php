<?php

namespace App\Support;

/** Mirror of PluginManager for widgets: scans widgets/{Name}/{Name}ServiceProvider.php; frontend surface discovery lives in kernel/widgetLoader.js. */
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
