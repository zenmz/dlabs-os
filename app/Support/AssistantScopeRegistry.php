<?php

namespace App\Support;

use Throwable;

/**
 * Scoped assistant chats. A package registers `provider => fn(array $ref, array $focus)` in boot(), answering its context
 * block (a string, or `{text, peer_content}` when the block holds member-written text); the assistant widget tells which
 * scope the calling chat belongs to through resolveCurrentUsing(). A singleton.
 */
class AssistantScopeRegistry
{
    /** @var array<string, callable(array, array): (string|array|null)> */
    private array $providers = [];

    /** @var (callable(): ?array)|null */
    private $current = null;

    /** @param  callable(array, array): (string|array|null)  $context  `$focus` is what the owner has selected inside the scope; null when the ref is unknown */
    public function register(string $provider, callable $context): void
    {
        $this->providers[$provider] = $context;
    }

    public function has(string $provider): bool
    {
        return isset($this->providers[$provider]);
    }

    /**
     * The block for this scope, or null when the provider or the ref is unknown, or the provider failed.
     *
     * @return array{text: string, peer_content: bool}|null
     */
    public function context(string $provider, array $ref, array $focus = []): ?array
    {
        $resolve = $this->providers[$provider] ?? null;
        if ($resolve === null) {
            return null;
        }
        try {
            $block = $resolve($ref, $focus);
        } catch (Throwable $e) {
            report($e);

            return null;
        }

        $text = is_array($block) ? ($block['text'] ?? null) : $block;
        if (! is_string($text) || trim($text) === '') {
            return null;
        }

        return ['text' => $text, 'peer_content' => is_array($block) && ($block['peer_content'] ?? false) === true];
    }

    /** @param  callable(): ?array  $resolve  answers `{provider, ref}` of the chat behind the current request, or null */
    public function resolveCurrentUsing(callable $resolve): void
    {
        $this->current = $resolve;
    }

    /**
     * Scope of the assistant chat making this request; null for an unscoped chat, a caller that is no assistant chat,
     * or when no assistant is installed.
     *
     * @return array{provider: string, ref: array}|null
     */
    public function current(): ?array
    {
        if ($this->current === null) {
            return null;
        }
        $scope = ($this->current)();

        return is_array($scope) && is_string($scope['provider'] ?? null) && is_array($scope['ref'] ?? null)
            ? ['provider' => $scope['provider'], 'ref' => $scope['ref']]
            : null;
    }
}
