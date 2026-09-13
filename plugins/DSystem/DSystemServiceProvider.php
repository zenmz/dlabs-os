<?php

namespace App\Plugins\DSystem;

use App\Support\McpToolRegistry;
use Illuminate\Support\ServiceProvider;

class DSystemServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadTranslationsFrom(__DIR__.'/lang', 'dsystem');

        $this->app->make(McpToolRegistry::class)->register([
            Mcp\Tools\ListItemsTool::class,
            Mcp\Tools\RebuildStatusTool::class,
            Mcp\Tools\UninstallTool::class,
        ]);
    }
}
