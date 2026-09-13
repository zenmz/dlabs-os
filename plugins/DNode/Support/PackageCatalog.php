<?php

namespace App\Plugins\DNode\Support;

use App\Support\ProtectedPackage;

/**
 * Paket terpasang di mesin ini, apa adanya dari manifest di filesystem.
 *
 * Manifest di-scan sendiri alih-alih meminjam `DSystemInventory`: paket sengaja tak
 * saling meng-import supaya tetap bisa di-pack/uninstall sendiri-sendiri (pola sama
 * dengan `VerifyBrowserOrigin` yang disalin sadar antar paket).
 */
final class PackageCatalog
{
    /** @return array<int, array{type: string, slug: string, name: string, version: ?string, dir: string, protected: bool, has_daemon: bool}> */
    public function all(): array
    {
        return array_values(array_merge(
            $this->scan('plugins', 'plugin'),
            $this->scan('widgets', 'widget'),
        ));
    }

    /** @return array{type: string, slug: string, name: string, version: ?string, dir: string, protected: bool, has_daemon: bool}|null */
    public function find(string $type, string $slug): ?array
    {
        foreach ($this->all() as $item) {
            if ($item['type'] === $type && $item['slug'] === $slug) {
                return $item;
            }
        }

        return null;
    }

    /** @return array<int, array<string, mixed>> */
    private function scan(string $dir, string $type): array
    {
        $items = [];

        foreach (glob(base_path($dir.'/*/manifest.json')) ?: [] as $path) {
            $manifest = json_decode((string) @file_get_contents($path), true);

            if (! is_array($manifest) || ! isset($manifest['slug'])) {
                continue;
            }

            $items[] = [
                'type' => $type,
                'slug' => (string) $manifest['slug'],
                'name' => (string) ($manifest['name'] ?? $manifest['slug']),
                'version' => isset($manifest['version']) ? (string) $manifest['version'] : null,
                'dir' => dirname($path),
                'protected' => ProtectedPackage::fromManifest($manifest),
                'has_daemon' => isset($manifest['daemon']) || isset($manifest['daemons']),
            ];
        }

        return $items;
    }
}
