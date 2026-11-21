<?php

namespace App\Widgets\AiChat;

use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Contracts\TurnTaint;
use App\AgentMesh\Events\AgentResultReceived;
use App\Events\P2pInboundEvent;
use App\Events\PluginChanged;
use App\Support\AssistantScopeRegistry;
use App\Support\McpToolRegistry;
use App\Widgets\AiChat\Listeners\HandleAgentQuery;
use App\Widgets\AiChat\Listeners\HandleDelegateProxyReply;
use App\Widgets\AiChat\Listeners\InvalidateSessionsOnPluginChange;
use App\Widgets\AiChat\Listeners\RecordLocalConfirmationResult;
use App\Widgets\AiChat\Mcp\Tools\Agent\AgentAskPeerTool;
use App\Widgets\AiChat\Mcp\Tools\Agent\AgentInvokeTool;
use App\Widgets\AiChat\Mcp\Tools\Agent\AgentListTool;
use App\Widgets\AiChat\Mcp\Tools\Agent\AgentRequestActionTool;
use App\Widgets\AiChat\Mcp\Tools\Agent\AgentResultsTool;
use App\Widgets\AiChat\Mcp\Tools\Agent\AgentThreadTool;
use App\Widgets\AiChat\Mcp\Tools\AskPeerAgentTool;
use App\Widgets\AiChat\Mcp\Tools\GetDesktopContextTool;
use App\Widgets\AiChat\Mcp\Tools\RecallTool;
use App\Widgets\AiChat\Services\AgentAnswerer;
use App\Widgets\AiChat\Services\AgentContactBudget;
use App\Widgets\AiChat\Services\AgentTurnTaint;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

class AiChatServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->app->bind(IsolatedAnswerer::class, AgentAnswerer::class);
        $this->app->bind(ContactBudget::class, AgentContactBudget::class);
        $this->app->bind(TurnTaint::class, AgentTurnTaint::class);
    }

    public function boot(): void
    {
        // Loaded outside the 'web' group: called via fetch, needs no session/CSRF.
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');

        // AskPeerAgentTool and the agent-mesh tools decide per request (shouldRegister) on agent_mesh.enabled.
        $this->app->make(McpToolRegistry::class)->register([
            RecallTool::class,
            GetDesktopContextTool::class,
            AskPeerAgentTool::class,
        ]);
        $this->app->make(McpToolRegistry::class)->register([
            AgentListTool::class,
            AgentInvokeTool::class,
            AgentAskPeerTool::class,
            AgentRequestActionTool::class,
            AgentResultsTool::class,
            AgentThreadTool::class,
        ]);

        // App tools ask the core registry which scope the calling chat belongs to; the session header answers it.
        $this->app->make(AssistantScopeRegistry::class)->resolveCurrentUsing(fn () => app(AgentTurnTaint::class)->scope());

        // Core stays free of widget dependencies: it emits PluginChanged, this widget reacts.
        Event::listen(PluginChanged::class, InvalidateSessionsOnPluginChange::class);

        Event::listen(P2pInboundEvent::class, HandleAgentQuery::class);

        Event::listen(P2pInboundEvent::class, HandleDelegateProxyReply::class);

        Event::listen(AgentResultReceived::class, RecordLocalConfirmationResult::class);
    }
}
