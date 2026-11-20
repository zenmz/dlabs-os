<?php

namespace App\KeyVault\MachineId;

use RuntimeException;

/** Picks the adapter from `PHP_OS_FAMILY` and normalizes the id (trim + lowercase + platform namespace). */
final class MachineIdResolver
{
    public static function detect(): MachineIdAdapter
    {
        return match (PHP_OS_FAMILY) {
            'Darwin' => new MacOsMachineId,
            'Windows' => new WindowsMachineId,
            'Linux' => new LinuxMachineId,
            default => throw new RuntimeException('Unsupported OS for machine-id: '.PHP_OS_FAMILY),
        };
    }

    /** `platform_namespace:lowercase(trim(machine_id))`, preventing cross-OS collisions. */
    public static function normalizedId(MachineIdAdapter $adapter): string
    {
        return $adapter->platformNamespace().':'.strtolower(trim($adapter->current()));
    }
}
