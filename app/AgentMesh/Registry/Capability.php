<?php

namespace App\AgentMesh\Registry;

use Closure;
use InvalidArgumentException;
use Laravel\Mcp\Server\Tool;

/** One capability on an agent card; `handler` runs it on this node and never leaves it. */
final readonly class Capability
{
    public const MODES = ['read', 'action'];

    /**
     * @param  array<string, mixed>  $inputSchema
     * @param  Closure(AgentCall): (AgentResult|array|string)  $handler
     * @param  list<class-string<Tool>>  $tools  scoped read tools a model answer may use; served only through the per-call agent MCP server
     */
    public function __construct(
        public string $id,
        public string $mode,
        public bool $model,
        public string $description,
        public array $inputSchema,
        public Closure $handler,
        public array $tools = [],
    ) {
        if (! preg_match('/^[a-z0-9][a-z0-9_-]*\.[a-z0-9_]+$/', $id)) {
            throw new InvalidArgumentException("Capability id must be {agent}.{name}: {$id}");
        }
        if (! in_array($mode, self::MODES, true)) {
            throw new InvalidArgumentException("Capability mode must be read or action: {$id}");
        }
    }

    public function agent(): string
    {
        return explode('.', $this->id, 2)[0];
    }

    /** @return array{id: string, mode: string, model: bool} */
    public function announced(): array
    {
        return ['id' => $this->id, 'mode' => $this->mode, 'model' => $this->model];
    }
}
