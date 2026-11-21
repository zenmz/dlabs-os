<?php

namespace App\AgentMesh\Answering;

use App\AgentMesh\Registry\AgentRegistry;
use Laravel\Mcp\Server;

/** The MCP server an isolated model session sees: only the scoped tools of the one capability its token was issued for. */
class AgentScopeServer extends Server
{
    protected string $name = 'DLabsOS agent scope';

    protected string $version = '1.0.0';

    protected string $instructions = <<<'MARKDOWN'
        Read-only tools for one project of the asking peer. They return only data the owner shares with that project.
        MARKDOWN;

    protected function boot(): void
    {
        $call = app()->bound(ScopedCall::class) ? app(ScopedCall::class) : null;
        $capability = $call === null ? null : app(AgentRegistry::class)->capability($call->capability);
        // a token issued before a capability turned owner-only must not keep serving its tools to the peer session
        $this->tools = $capability === null || $capability->ownerOnly ? [] : $capability->tools;
    }
}
