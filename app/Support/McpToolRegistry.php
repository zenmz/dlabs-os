<?php

namespace App\Support;

use Laravel\Mcp\Server\Tool;

/**
 * Registry tool MCP lintas plugin/widget. Core (DlabsServer) meng-agregasi tool dari sini
 * tanpa hard-dependency ke plugin mana pun — tiap plugin/widget mendaftarkan kelas tool-nya
 * di `boot()` service provider masing-masing via `register()`. Pola sejajar dengan loop
 * provider di AppServiceProvider (core tak tahu plugin konkret).
 *
 * Singleton (di-bind di AppServiceProvider). Di Octane, provider plugin boot sekali per
 * worker → registry terisi sekali & bertahan selama worker hidup.
 */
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
