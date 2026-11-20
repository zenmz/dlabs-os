<?php

namespace App\Support;

use Laravel\Mcp\Server\Tool;

/** Cross-plugin MCP tool registry; each plugin/widget registers its tool classes in its provider boot(). A singleton: fills once per Octane worker. */
class McpToolRegistry
{
    /** @var array<class-string<Tool>, class-string<Tool>> */
    private array $tools = [];

    /**
     * @param  class-string<Tool>|array<int, class-string<Tool>>  $toolClass
     */
    public function register(string|array $toolClass): void
    {
        foreach ((array) $toolClass as $class) {
            $this->tools[$class] = $class;
        }
    }

    /** @return array<int, class-string<Tool>> */
    public function toolClasses(): array
    {
        return array_values($this->tools);
    }
}
