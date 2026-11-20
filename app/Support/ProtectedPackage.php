<?php

namespace App\Support;

/**
 * Single rule for the manifest flag `"protected": true` (plugins and widgets).
 * Protected packages ship with core, are free, and are the recovery path, so they cannot be removed.
 */
class ProtectedPackage
{
    /** @param array<string, mixed>|null $manifest */
    public static function fromManifest(?array $manifest): bool
    {
        return ($manifest['protected'] ?? false) === true;
    }

    /** Reads the manifest at a path; missing or broken counts as not protected. */
    public static function fromManifestPath(?string $path): bool
    {
        if ($path === null || ! is_file($path)) {
            return false;
        }

        $manifest = json_decode((string) @file_get_contents($path), true);

        return is_array($manifest) && self::fromManifest($manifest);
    }

    /** User-facing reason, identical on every removal path. */
    public static function reason(string $slug): string
    {
        return "Package \"{$slug}\" is protected (\"protected\": true in the manifest): it ships with core "
            .'and is needed to recover the system, so it cannot be removed — not even with --force.';
    }
}
