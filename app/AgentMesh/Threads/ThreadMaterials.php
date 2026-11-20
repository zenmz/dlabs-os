<?php

namespace App\AgentMesh\Threads;

use App\AgentMesh\Models\AgentThread;
use Closure;

/**
 * Answers `thread.ask` on the opener's node: the package that opened the thread registers a resolver for its
 * `materials_ref` prefix (`{prefix}:...`), which answers only from the materials attached to that thread.
 */
class ThreadMaterials
{
    /** @var array<string, array{resolver: Closure(AgentThread, string): array, model: bool}> */
    private array $resolvers = [];

    /** `$model`: the resolver calls a model, so the opener's contact budget is checked first. */
    public function register(string $prefix, Closure $resolver, bool $model = true): void
    {
        $this->resolvers[$prefix] = ['resolver' => $resolver, 'model' => $model];
    }

    /** @return array{resolver: Closure(AgentThread, string): array, model: bool}|null */
    public function entryFor(?string $materialsRef): ?array
    {
        if ($materialsRef === null || ! str_contains($materialsRef, ':')) {
            return null;
        }

        return $this->resolvers[explode(':', $materialsRef, 2)[0]] ?? null;
    }
}
