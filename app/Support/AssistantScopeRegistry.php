<?php

namespace App\Support;

use Throwable;

/** Context blocks for scoped assistant chats; a package registers `provider => fn(array $ref): ?string` in boot(), the assistant only reads. A singleton. */
class AssistantScopeRegistry
{
    /** @var array<string, callable(array): ?string> */
    private array $providers = [];

    /** @param  callable(array): ?string  $context  null when the ref is unknown to the package */
    public function register(string $provider, callable $context): void
    {
        $this->providers[$provider] = $context;
    }

    public function has(string $provider): bool
    {
        return isset($this->providers[$provider]);
    }

    /** The block for this scope, or null when the provider or the ref is unknown, or the provider failed. */
    public function context(string $provider, array $ref): ?string
    {
        $resolve = $this->providers[$provider] ?? null;
        if ($resolve === null) {
            return null;
        }
        try {
            $block = $resolve($ref);
        } catch (Throwable $e) {
            report($e);

            return null;
        }

        return is_string($block) && trim($block) !== '' ? $block : null;
    }
}
