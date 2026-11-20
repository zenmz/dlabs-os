<?php

namespace App\Plugins\DMarket\Package;

/** `path` is only set once the bytes have passed `ArtifactVerifier`. */
final readonly class ArtifactFetchResult
{
    /**
     * @param  string[]  $attempts  per-source notes for the operator
     */
    private function __construct(
        public bool $ok,
        public ?string $path = null,
        public ?string $source = null,
        public ?string $reason = null,
        public array $attempts = [],
        // a source could not be reached: retryable, unlike "no bytes" or "rejected by verification"
        public bool $unreachable = false,
    ) {}

    /** @param string[] $attempts */
    public static function verified(string $path, string $source, array $attempts = []): self
    {
        return new self(true, $path, $source, null, $attempts);
    }

    /** @param string[] $attempts */
    public static function failed(string $reason, array $attempts = [], bool $unreachable = false): self
    {
        return new self(false, null, null, $reason, $attempts, $unreachable);
    }
}
