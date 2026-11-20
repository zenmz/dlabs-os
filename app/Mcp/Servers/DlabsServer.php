<?php

namespace App\Mcp\Servers;

use App\Support\McpToggleStore;
use App\Support\McpToolRegistry;
use Laravel\Mcp\Server;

/** Pure aggregator MCP server: all tools are contributed by plugins/widgets via McpToolRegistry and rebuilt on every boot(). */
class DlabsServer extends Server
{
    protected string $name = 'DLabsOS';

    protected string $version = '1.0.0';

    protected string $instructions = <<<'MARKDOWN'
        Tools for the DLabsOS personal assistant: recalling old conversations, reading the desktop state,
        and operating installed plugin features (e.g. DWebEnv). Call a tool when the
        answer depends on memory, desktop state, or an action on the user's server.
        MARKDOWN;

    protected function boot(): void
    {
        $toggles = app(McpToggleStore::class);

        if (! $toggles->globalEnabled()) {
            $this->tools = [];

            return;
        }

        $this->tools = array_values(array_filter(
            app(McpToolRegistry::class)->toolClasses(),
            fn (string $class): bool => $toggles->isToolEnabled(app($class)->name()),
        ));
    }
}
