<?php

namespace App\Plugins\DMarket\Package;

/**
 * Kosakata platform artifact — nilai yang boleh muncul di `PackageRelease::$platform`
 * dan yang dipakai penerima untuk memutuskan "release ini jalan di mesin saya?".
 *
 * Dipisah dari `PackageRelease` supaya penerbit (form/CLI) dan penerima (verifier)
 * memakai daftar yang sama; string bebas di dua sisi berarti release yang tak akan
 * pernah cocok dengan siapa pun tanpa ada yang menyadarinya.
 */
final class PackagePlatform
{
    public const string MACOS = 'macos';

    public const string WINDOWS = 'windows';

    public const string LINUX = 'linux';

    /** @return string[] termasuk `any` (cocok di mana pun) */
    public static function all(): array
    {
        return [PackageRelease::PLATFORM_ANY, self::MACOS, self::WINDOWS, self::LINUX];
    }

    public static function isKnown(string $platform): bool
    {
        return in_array($platform, self::all(), true);
    }

    /** Platform host ini. `PHP_OS_FAMILY` sudah menormalkan Darwin/BSD/Windows. */
    public static function current(): string
    {
        return match (PHP_OS_FAMILY) {
            'Darwin' => self::MACOS,
            'Windows' => self::WINDOWS,
            default => self::LINUX,
        };
    }
}
