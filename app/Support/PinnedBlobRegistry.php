<?php

namespace App\Support;

/**
 * Cross-package registry of blob sources that must stay pinned in the daemon; each package registers in its provider boot().
 * Sources return blob ids; the command filters what the daemon actually has. A singleton: fills once per Octane worker.
 */
class PinnedBlobRegistry
{
    /** @var array<string, callable(): iterable<string>> */
    private array $sources = [];

    /** @param  callable(): iterable<string>  $source */
    public function register(string $label, callable $source): void
    {
        $this->sources[$label] = $source;
    }

    /** @return array<string, callable(): iterable<string>> */
    public function sources(): array
    {
        return $this->sources;
    }
}
