<?php

namespace App\Support;

use App\Contracts\InstalledSurfaces;

/**
 * Katalog permukaan terpasang dari manifest di filesystem — satu-satunya
 * sumber kebenaran yang sama dengan yang dipakai desktop: `PluginManager`
 * untuk plugin (`plugins/*&#47;manifest.json`) dan direktori widget yang
 * juga di-scan `kernel/widgetLoader.js`.
 *
 * Tinggal di `App\Support`, bukan di `App\Licensing`: mesin lisensi cukup tahu
 * kontraknya (lihat `App\Contracts\InstalledSurfaces`) dan tak boleh menyeret
 * kode plugin — kalau plugin dilepas semua, gerbang lisensi tetap hidup dan
 * jawabannya cuma jadi daftar kosong.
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
     * Widget tak punya manager PHP untuk katalog (`WidgetManager` hanya
     * men-scan backend opsional) — daftar lengkapnya memang hidup di
     * filesystem frontend.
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
