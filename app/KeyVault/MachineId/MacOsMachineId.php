<?php

namespace App\KeyVault\MachineId;

use RuntimeException;

/** `IOPlatformUUID` via `ioreg`. */
final class MacOsMachineId implements MachineIdAdapter
{
    /** @param  (callable(string): ?string)|null  $commandRunner  test override (default: shell_exec) */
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
            throw new RuntimeException('Failed to run `ioreg` to read IOPlatformUUID.');
        }

        if (! preg_match('/"IOPlatformUUID"\s*=\s*"([^"]+)"/', $output, $matches)) {
            throw new RuntimeException('IOPlatformUUID not found in `ioreg` output.');
        }

        return $matches[1];
    }
}
