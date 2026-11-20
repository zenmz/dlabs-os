<?php

namespace App\Plugins\DMarket\Package;

/** Platform vocabulary shared by publisher and receiver. */
final class PackagePlatform
{
    public const string MACOS = 'macos';

    public const string WINDOWS = 'windows';

    public const string LINUX = 'linux';

    /** @return string[] including `any` (matches everywhere) */
    public static function all(): array
    {
        return [PackageRelease::PLATFORM_ANY, self::MACOS, self::WINDOWS, self::LINUX];
    }

    public static function isKnown(string $platform): bool
    {
        return in_array($platform, self::all(), true);
    }

    public static function current(): string
    {
        return match (PHP_OS_FAMILY) {
            'Darwin' => self::MACOS,
            'Windows' => self::WINDOWS,
            default => self::LINUX,
        };
    }
}
