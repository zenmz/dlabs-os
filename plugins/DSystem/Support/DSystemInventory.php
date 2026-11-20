<?php

namespace App\Plugins\DSystem\Support;

use App\Support\ProtectedPackage;

/** Source of truth for installed widgets/plugins: scans each package manifest; `removable` derives from the manifest `"protected": true` flag. */
class DSystemInventory
{
    /** Lets the frontend recognise its own card; not a protection rule. */
    public const SELF_SLUG = 'dsystem';

    /** @return array{widgets: array, plugins: array, self: string} */
    public function all(): array
    {
        return [
            'widgets' => $this->widgets(),
            'plugins' => $this->plugins(),
            'self' => self::SELF_SLUG,
        ];
    }

    /** Find one item by type + slug, or null. */
    public function find(string $type, string $slug): ?array
    {
        $list = $type === 'widget' ? $this->widgets() : $this->plugins();

        foreach ($list as $item) {
            if ($item['slug'] === $slug) {
                return $item;
            }
        }

        return null;
    }

    /** @return array<int, array> */
    private function plugins(): array
    {
        $out = [];

        foreach (glob(base_path('plugins/*/manifest.json')) as $manifestPath) {
            $manifest = json_decode(@file_get_contents($manifestPath), true);

            if (! is_array($manifest) || empty($manifest['slug'])) {
                continue;
            }

            $packageDir = dirname($manifestPath);
            $backendName = basename($packageDir);

            $out[] = [
                'type' => 'plugin',
                'slug' => $manifest['slug'],
                'name' => $manifest['name'] ?? $manifest['slug'],
                'description' => $manifest['description'] ?? '',
                'icon' => $manifest['icon'] ?? null,
                'backend' => $backendName,
                'hasMigrations' => is_dir($packageDir.'/database/migrations'),
                'removable' => ! ProtectedPackage::fromManifest($manifest),
            ];
        }

        return $out;
    }

    /** @return array<int, array> */
    private function widgets(): array
    {
        $out = [];

        foreach (glob(base_path('widgets/*/manifest.json')) as $manifestPath) {
            $manifest = json_decode(@file_get_contents($manifestPath), true);

            if (! is_array($manifest)) {
                continue;
            }

            $packageDir = dirname($manifestPath);
            $slug = $manifest['slug'] ?? basename($packageDir);
            $backendName = ! empty($manifest['backend']) ? $manifest['backend'] : null;

            $out[] = [
                'type' => 'widget',
                'slug' => $slug,
                'name' => $manifest['name'] ?? $slug,
                'description' => $manifest['description'] ?? '',
                'icon' => $manifest['icon'] ?? null,
                'backend' => $backendName,
                'hasMigrations' => is_dir($packageDir.'/database/migrations'),
                'removable' => ! ProtectedPackage::fromManifest($manifest),
            ];
        }

        return $out;
    }
}
