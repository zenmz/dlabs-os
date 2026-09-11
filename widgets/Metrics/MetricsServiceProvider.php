<?php

namespace App\Widgets\Metrics;

use App\Support\McpToolRegistry;
use Illuminate\Support\ServiceProvider;

/**
 * Backend widget Metrics — data metrik nyata di-stream metricsd LANGSUNG ke browser
 * (SSE, lihat daemons/metrics/). Provider ini menyumbang: (1) tool MCP jembatan
 * Laravel/asisten ke daemon (Mcp/Tools/), dan (2) route kecil api/metrics/info yang
 * mengabarkan base daemon utk browser (perlu di Docker multi-peer, port host per-peer).
 * Di-scan otomatis oleh WidgetManager (app/Widgets/*).
 */
class MetricsServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->app->make(McpToolRegistry::class)->register([
            Mcp\Tools\SnapshotTool::class,
            Mcp\Tools\HistoryTool::class,
        ]);

        // Route di luar grup 'web' (seperti widget greeting/ai-chat) — GET-only, dipanggil
        // via fetch, tak butuh sesi/CSRF, tanpa route-model-binding.
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
