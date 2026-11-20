<?php

namespace App\Support;

/**
 * Cross-package registry of directories the code tools may browse.
 * Keeps the core free of plugin imports and packages unaware of each other; sources return absolute paths and the reader (PathGuard) validates them.
 * A singleton: package providers boot once per Octane worker, so it fills once.
 */
class CodeRootRegistry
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

    /**
     * Paths from all sources, deduplicated; a throwing source is skipped so one unmigrated package cannot hide every root.
     *
     * @return array<int, string>
     */
    public function paths(): array
    {
        $paths = [];

        foreach ($this->sources as $source) {
            try {
                foreach ($source() as $path) {
                    $path = (string) $path;

                    if ($path !== '') {
                        $paths[$path] = true;
                    }
                }
            } catch (\Throwable) {
                continue;
            }
        }

        return array_keys($paths);
    }
}
