<?php

namespace App\KeyVault\Support;

/** Atomic (tmp+rename) file write with strict permissions, so a crash mid-write never leaves a partial file. */
final class AtomicFile
{
    public static function write(string $path, string $contents): void
    {
        $dir = dirname($path);
        if (! is_dir($dir)) {
            mkdir($dir, 0700, true);
        }

        $tmp = $path.'.tmp-'.bin2hex(random_bytes(8));
        file_put_contents($tmp, $contents, LOCK_EX);
        self::restrictPermissions($tmp);
        rename($tmp, $path);
        self::restrictPermissions($path);
    }

    public static function read(string $path): ?string
    {
        return is_file($path) ? file_get_contents($path) : null;
    }

    private static function restrictPermissions(string $path): void
    {
        if (DIRECTORY_SEPARATOR === '/') {
            chmod($path, 0600);
        }
    }
}
