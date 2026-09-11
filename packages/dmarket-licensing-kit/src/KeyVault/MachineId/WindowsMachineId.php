<?php

namespace DLabs\DMarketLicensingKit\KeyVault\MachineId;

use RuntimeException;

/**
 * `MachineGuid` dari `HKLM\SOFTWARE\Microsoft\Cryptography` via `reg query`.
 * TIDAK bisa diverifikasi nyata di lingkungan macOS ini — diuji via
 * commandRunner mock (fixture output `reg query`).
 */
final class WindowsMachineId implements MachineIdAdapter
{
    /** @param  (callable(string): ?string)|null  $commandRunner  override utk test (default: shell_exec) */
    public function __construct(private $commandRunner = null)
    {
        $this->commandRunner ??= static fn (string $command): ?string => shell_exec($command);
    }

    public function platformNamespace(): string
    {
        return 'windows';
    }

    public function current(): string
    {
        $output = ($this->commandRunner)('reg query "HKLM\SOFTWARE\Microsoft\Cryptography" /v MachineGuid');

        if ($output === null || $output === '') {
            throw new RuntimeException('Gagal menjalankan `reg query` untuk membaca MachineGuid.');
        }

        if (! preg_match('/MachineGuid\s+REG_SZ\s+([0-9a-fA-F-]+)/', $output, $matches)) {
            throw new RuntimeException('MachineGuid tidak ditemukan di output `reg query`.');
        }

        return $matches[1];
    }
}
