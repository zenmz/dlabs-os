<?php

namespace App\Mcp\Tools;

use App\Contracts\InstalledSurfaces;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * READ. Mengetahui seluruh paket (plugin & widget) yang terpasang di DLabsOS saat ini.
 * Dimiliki CORE dan memanfaatkan kontrak `InstalledSurfaces` tanpa dependensi ke paket konkret.
 */
class DesktopListPackagesTool extends Tool
{
    protected string $name = 'desktop.list_installed_packages';

    protected string $description = 'Daftar seluruh paket (plugin dan widget) yang terpasang di DLabsOS saat ini beserta slug-nya. Panggil saat model butuh tahu kapabilitas/paket apa saja yang tersedia di desktop.';

    public function handle(Request $request, InstalledSurfaces $surfaces): Response
    {
        return Response::json([
            'plugins' => $surfaces->pluginSlugs(),
            'widgets' => $surfaces->widgetSlugs(),
            'total_installed' => count($surfaces->pluginSlugs()) + count($surfaces->widgetSlugs()),
        ]);
    }
}
