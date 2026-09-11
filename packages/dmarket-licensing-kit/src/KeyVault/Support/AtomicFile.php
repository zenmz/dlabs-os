<?php

namespace DLabs\DMarketLicensingKit\KeyVault\Support;

/**
 * Tulis file atomik (tmp+rename) + permission ketat — port PHP dari pola
 * Rust `daemons/p2p/src/util.rs::atomic_write`/`set_permissions_0600`.
 * Dipakai semua state sensitif KeyVault (envelope, attempt tracker) supaya
 * proses yang crash di tengah write tak pernah meninggalkan file setengah
 * tertulis/corrupt.
 */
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
