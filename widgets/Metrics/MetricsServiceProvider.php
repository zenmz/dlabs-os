<?php

namespace App\Widgets\Metrics;

use App\Support\McpToolRegistry;
use Illuminate\Support\ServiceProvider;

class MetricsServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->app->make(McpToolRegistry::class)->register([
            Mcp\Tools\SnapshotTool::class,
            Mcp\Tools\HistoryTool::class,
        ]);

        // outside the 'web' group: GET-only, called via fetch, needs no session/CSRF
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
