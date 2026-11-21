<?php

namespace App\AgentMesh\Registry;

use Closure;
use InvalidArgumentException;
use Laravel\Mcp\Server\Tool;

/** One capability on an agent card; `handler` runs it on this node and never leaves it. */
final readonly class Capability
{
    public const MODES = ['read', 'action'];

    public const ASYNC_MAX_MINUTES = 43200;

    /**
     * @param  array<string, mixed>  $inputSchema
     * @param  Closure(AgentCall): (AgentResult|array|string)  $handler
     * @param  list<class-string<Tool>>  $tools  scoped read tools a model answer may use; served only through the per-call agent MCP server
     * @param  int|null  $asyncMaxMinutes  how long a `pending` action may run before it ends `failed` / `expired`; null = agent_mesh.async_max_minutes
     * @param  bool  $peerContent  results can carry text other members wrote; reading one counts as peer data for the owner's turn
     * @param  bool  $ownerOnly  for this node's owner only: never announced, and a peer naming it is answered `unavailable`
     */
    public function __construct(
        public string $id,
        public string $mode,
        public bool $model,
        public string $description,
        public array $inputSchema,
        public Closure $handler,
        public array $tools = [],
        public ?int $asyncMaxMinutes = null,
        public bool $peerContent = false,
        public bool $ownerOnly = false,
    ) {
        if (! preg_match('/^[a-z0-9][a-z0-9_-]*\.[a-z0-9_]+$/', $id)) {
            throw new InvalidArgumentException("Capability id must be {agent}.{name}: {$id}");
        }
        if (! in_array($mode, self::MODES, true)) {
            throw new InvalidArgumentException("Capability mode must be read or action: {$id}");
        }
        if ($asyncMaxMinutes !== null && ($asyncMaxMinutes < 1 || $asyncMaxMinutes > self::ASYNC_MAX_MINUTES)) {
            throw new InvalidArgumentException('Capability asyncMaxMinutes must be 1..'.self::ASYNC_MAX_MINUTES.": {$id}");
        }
    }

    public static function defaultAsyncMinutes(): int
    {
        return max(1, min(self::ASYNC_MAX_MINUTES, (int) config('agent_mesh.async_max_minutes', 240)));
    }

    public function asyncMinutes(): int
    {
        return $this->asyncMaxMinutes ?? self::defaultAsyncMinutes();
    }

    public function agent(): string
    {
        return explode('.', $this->id, 2)[0];
    }

    /** @return array{id: string, mode: string, model: bool, async_max_minutes?: int} */
    public function announced(): array
    {
        return ['id' => $this->id, 'mode' => $this->mode, 'model' => $this->model]
            + ($this->mode === 'action' ? ['async_max_minutes' => $this->asyncMinutes()] : []);
    }
}
