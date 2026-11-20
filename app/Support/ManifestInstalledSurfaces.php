<?php

namespace App\Support;

use App\Contracts\InstalledSurfaces;

/**
 * Installed-surface catalog read from manifests on disk, the same source the desktop uses.
 * Lives in Support, not Licensing, so the license engine only knows the contract and never drags in plugin code.
 */
final class ManifestInstalledSurfaces implements InstalledSurfaces
{
    public function __construct(private readonly PluginManager $plugins) {}

    /** @return string[] */
    public function pluginSlugs(): array
    {
        return array_values(array_filter(array_map(
            fn (array $manifest) => $manifest['slug'] ?? null,
            $this->plugins->all(),
        )));
    }

    /**
     * Widgets have no PHP catalog manager (WidgetManager only scans the optional backend), so the filesystem is the source.
     *
     * @return string[]
     */
    public function widgetSlugs(): array
    {
        $slugs = [];

        foreach (glob(base_path('widgets/*/manifest.json')) ?: [] as $path) {
            $manifest = json_decode((string) file_get_contents($path), true);
            if (is_array($manifest) && isset($manifest['slug'])) {
                $slugs[] = $manifest['slug'];
            }
        }

        return $slugs;
    }
}
