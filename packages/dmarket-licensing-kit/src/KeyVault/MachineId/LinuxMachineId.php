<?php

namespace DLabs\DMarketLicensingKit\KeyVault\MachineId;

use RuntimeException;

/** Baca langsung `/etc/machine-id`. TIDAK bisa diverifikasi nyata di lingkungan macOS ini. */
final class LinuxMachineId implements MachineIdAdapter
{
    /** @param  (callable(string): ?string)|null  $fileReader  override utk test (default: file_get_contents kalau ada) */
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
            throw new RuntimeException("Gagal membaca machine-id dari {$this->path}.");
        }

        return trim($contents);
    }
}
