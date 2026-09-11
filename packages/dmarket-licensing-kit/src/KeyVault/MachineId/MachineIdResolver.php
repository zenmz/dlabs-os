<?php

namespace DLabs\DMarketLicensingKit\KeyVault\MachineId;

use RuntimeException;

/** Pilih adapter dari `PHP_OS_FAMILY` + normalisasi id (trim + lowercase + namespace platform). */
final class MachineIdResolver
{
    public static function detect(): MachineIdAdapter
    {
        return match (PHP_OS_FAMILY) {
            'Darwin' => new MacOsMachineId,
            'Windows' => new WindowsMachineId,
            'Linux' => new LinuxMachineId,
            default => throw new RuntimeException('OS tidak didukung untuk machine-id: '.PHP_OS_FAMILY),
        };
    }

    /**
     * `platform_namespace:lowercase(trim(machine_id))` — mencegah collision
     * lintas OS kalau file envelope ketuker antar instalasi.
     */
    public static function normalizedId(MachineIdAdapter $adapter): string
    {
        return $adapter->platformNamespace().':'.strtolower(trim($adapter->current()));
    }
}
