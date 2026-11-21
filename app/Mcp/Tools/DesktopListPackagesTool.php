<?php

namespace App\Mcp\Tools;

use App\Contracts\InstalledSurfaces;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

/** READ. Lists installed plugins and widgets via the `InstalledSurfaces` contract. */
#[IsReadOnly]
class DesktopListPackagesTool extends Tool
{
    protected string $name = 'desktop.list_installed_packages';

    protected string $description = 'Lists all packages (plugins and widgets) currently installed in DLabsOS with their slugs. Call when the model needs to know which capabilities/packages are available on the desktop.';

    public function handle(Request $request, InstalledSurfaces $surfaces): Response
    {
        return Response::json([
            'plugins' => $surfaces->pluginSlugs(),
            'widgets' => $surfaces->widgetSlugs(),
            'total_installed' => count($surfaces->pluginSlugs()) + count($surfaces->widgetSlugs()),
        ]);
    }
}
