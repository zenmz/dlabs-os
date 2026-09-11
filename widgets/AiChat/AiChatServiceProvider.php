<?php

namespace App\Widgets\AiChat;

use App\Events\P2pInboundEvent;
use App\Events\PluginChanged;
use App\Support\McpToolRegistry;
use App\Widgets\AiChat\Listeners\HandleAgentQuery;
use App\Widgets\AiChat\Listeners\HandleDelegateProxyReply;
use App\Widgets\AiChat\Listeners\InvalidateSessionsOnPluginChange;
use App\Widgets\AiChat\Mcp\Tools\AskPeerAgentTool;
use App\Widgets\AiChat\Mcp\Tools\GetDesktopContextTool;
use App\Widgets\AiChat\Mcp\Tools\RecallTool;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

/**
 * Backend paket widget AiChat — di-scan & di-register oleh WidgetManager
 * (app/Widgets/*). Memuat route API (api/ai-chat/*) + migration tabel
 * ai_chat_sessions milik widget ini. Frontend-nya di resources/js/widgets/ai-chat.
 */
class AiChatServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        // Route di-load di luar grup 'web' (seperti route plugin) — ai-chat dipanggil
        // via fetch, tidak butuh sesi/CSRF (URI api/ai-chat/* juga di-exempt CSRF di
        // bootstrap/app.php). Tidak ada route-model-binding, jadi tak perlu middleware
        // SubstituteBindings eksplisit.
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');

        // Widget AiChat menyumbang tool "inti" asisten (recall + konteks desktop) ke
        // DlabsServer lewat registry — pola sama seperti plugin lain menyumbang tool-nya.
        $this->app->make(McpToolRegistry::class)->register([
            RecallTool::class,
            GetDesktopContextTool::class,
            AskPeerAgentTool::class,
        ]);

        // Saat plugin/widget di-install/uninstall → invalidate sesi asisten supaya daftar
        // tool MCP-nya refresh (lihat listener). Core memancarkan PluginChanged; widget ini
        // yang menanggapi (jaga core 0-dependency ke widget).
        Event::listen(PluginChanged::class, InvalidateSessionsOnPluginChange::class);

        // Jalur AI↔AI (lihat AskPeerAgentTool): `agent_query` masuk (via `p2p:listen`)
        // dijawab pakai sesi Claude lokal widget ini — makanya listener-nya di sini,
        // bukan core (core tetap 0-dependency ke AiChatService).
        Event::listen(P2pInboundEvent::class, HandleAgentQuery::class);

        // Jalur HUMAN→AI proxy (toggle manual, lihat P2pController::delegateConfig()).
        Event::listen(P2pInboundEvent::class, HandleDelegateProxyReply::class);
    }
}
