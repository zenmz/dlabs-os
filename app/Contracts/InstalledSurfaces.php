<?php

namespace App\Contracts;

/** Lists installed plugin and widget slugs without core importing `App\Plugins\*`; implemented in `App\Support`. */
interface InstalledSurfaces
{
    /** @return string[] installed plugin slugs */
    public function pluginSlugs(): array;

    /** @return string[] installed widget slugs */
    public function widgetSlugs(): array;
}
