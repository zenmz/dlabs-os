<?php

namespace App\KeyVault\MachineId;

use RuntimeException;

/** `MachineGuid` from `HKLM\SOFTWARE\Microsoft\Cryptography` via `reg query`. */
final class WindowsMachineId implements MachineIdAdapter
{
    /** @param  (callable(string): ?string)|null  $commandRunner  test override (default: shell_exec) */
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
            throw new RuntimeException('Failed to run `reg query` to read MachineGuid.');
        }

        if (! preg_match('/MachineGuid\s+REG_SZ\s+([0-9a-fA-F-]+)/', $output, $matches)) {
            throw new RuntimeException('MachineGuid not found in `reg query` output.');
        }

        return $matches[1];
    }
}
