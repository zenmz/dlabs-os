<?php

namespace App\KeyVault\MachineId;

use RuntimeException;

/** Reads `/etc/machine-id` directly. */
final class LinuxMachineId implements MachineIdAdapter
{
    /** @param  (callable(string): ?string)|null  $fileReader  test override (default: file_get_contents if present) */
    public function __construct(private string $path = '/etc/machine-id', private $fileReader = null)
    {
        $this->fileReader ??= static fn (string $path): ?string => is_file($path) ? file_get_contents($path) : null;
    }

    public function platformNamespace(): string
    {
        return 'linux';
    }

    public function current(): string
    {
        $contents = ($this->fileReader)($this->path);

        if ($contents === null || trim($contents) === '') {
            throw new RuntimeException("Failed to read machine-id from {$this->path}.");
        }

        return trim($contents);
    }
}
