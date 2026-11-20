<?php

namespace App\Commerce;

/** Non-throwing verification result; non-null `missingRefs` means verification is waiting on objects not yet received. */
final readonly class VerifyResult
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
