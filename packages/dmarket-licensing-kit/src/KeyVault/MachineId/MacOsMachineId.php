<?php

namespace DLabs\DMarketLicensingKit\KeyVault\MachineId;

use RuntimeException;

/** `IOPlatformUUID` via `ioreg` — satu-satunya adapter yang bisa diverifikasi nyata di instalasi ini (macOS). */
final class MacOsMachineId implements MachineIdAdapter
{
    /** @param  (callable(string): ?string)|null  $commandRunner  override utk test (default: shell_exec) */
    public function __construct(private $commandRunner = null)
    {
        $this->commandRunner ??= static fn (string $command): ?string => shell_exec($command);
    }

    public function platformNamespace(): string
    {
        return 'darwin';
    }

    public function current(): string
    {
        $output = ($this->commandRunner)('ioreg -rd1 -c IOPlatformExpertDevice');

        if ($output === null || $output === '') {
            throw new RuntimeException('Gagal menjalankan `ioreg` untuk membaca IOPlatformUUID.');
        }

        if (! preg_match('/"IOPlatformUUID"\s*=\s*"([^"]+)"/', $output, $matches)) {
            throw new RuntimeException('IOPlatformUUID tidak ditemukan di output `ioreg`.');
        }

        return $matches[1];
    }
}
