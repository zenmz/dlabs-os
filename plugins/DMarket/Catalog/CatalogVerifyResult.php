<?php

namespace App\Plugins\DMarket\Catalog;

/** Non-null `missingRefs` means verification stopped on an object not yet arrived; callers quarantine instead of rejecting. */
final readonly class CatalogVerifyResult
{
    private function __construct(
        public bool $valid,
        public ?string $reason = null,
        public ?array $missingRefs = null,
    ) {}

    public static function ok(): self
    {
        return new self(true);
    }

    public static function invalid(string $reason): self
    {
        return new self(false, $reason);
    }

    /** @param  string[]  $refs */
    public static function missing(array $refs, string $reason): self
    {
        return new self(false, $reason, $refs);
    }

    public function isMissing(): bool
    {
        return $this->missingRefs !== null;
    }
}
