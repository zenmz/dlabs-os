<?php

namespace App\Mcp\Servers;

use App\AgentMesh\Policy\Defaults;
use App\Mcp\Attributes\AllowedWithPeerData;
use App\Support\McpToggleStore;
use App\Support\McpToolRegistry;
use Laravel\Mcp\Server;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;
use ReflectionClass;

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
        $this->tools = self::offeredTools();
    }

    /** @return list<class-string> the registry tools this request may see: toggles, and the peer-data gate */
    public static function offeredTools(): array
    {
        $toggles = app(McpToggleStore::class);
        if (! $toggles->globalEnabled()) {
            return [];
        }
        $peerData = Defaults::taint()->tainted();

        return array_values(array_filter(
            app(McpToolRegistry::class)->toolClasses(),
            fn (string $class): bool => $toggles->isToolEnabled(app($class)->name()) && (! $peerData || self::allowedWithPeerData($class)),
        ));
    }

    /**
     * In a chat that holds member-written text only read-only tools and tools that apply the peer-data rules
     * themselves are offered; every other writer (system, desktop, and plugin tools without #[IsReadOnly]) is absent.
     */
    public static function allowedWithPeerData(string $class): bool
    {
        // attributes are not inherited, so the base class of a tool family (e.g. the agent-mesh tools) counts too
        for ($reflection = new ReflectionClass($class); $reflection !== false; $reflection = $reflection->getParentClass()) {
            foreach ($reflection->getAttributes(IsReadOnly::class) as $attribute) {
                if ($attribute->newInstance()->value === true) {
                    return true;
                }
            }
            if ($reflection->getAttributes(AllowedWithPeerData::class) !== []) {
                return true;
            }
        }

        return false;
    }
}
