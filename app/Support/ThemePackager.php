<?php

namespace App\Support;

use Illuminate\Support\Facades\File;
use RuntimeException;
use ZipArchive;

/**
 * Pack/install/uninstall paket tema (skin). Tema = folder rata resources/themes/{slug}/
 * berisi manifest.json + theme.css (CSS override token --dlabsos-*). Beda dari
 * PluginPackager: tak ada split frontend/backend, tak ada rebuild — tema di-load
 * RUNTIME lewat <link> (lihat ThemeController + skinStore.js). Zip = isi folder tema
 * di root (manifest.json + theme.css [+ aset opsional]).
 */
class ThemePackager
{
    private const SLUG_PATTERN = '/^[a-z0-9-]+$/';

    public function __construct(private string $themesDir) {}

    public function pack(string $slug, string $output): string
    {
        $dir = "{$this->themesDir}/{$slug}";
        if (! is_dir($dir)) {
            throw new RuntimeException("Tema '{$slug}' tak ditemukan di {$dir}.");
        }
        foreach (['manifest.json', 'theme.css'] as $required) {
            if (! is_file("{$dir}/{$required}")) {
                throw new RuntimeException("Tema '{$slug}' tak punya {$required}.");
            }
        }

        File::ensureDirectoryExists(dirname($output));
        $zip = new ZipArchive;
        if ($zip->open($output, ZipArchive::CREATE | ZipArchive::OVERWRITE) !== true) {
            throw new RuntimeException("Gagal membuat zip di {$output}.");
        }
        foreach (File::allFiles($dir) as $file) {
            $zip->addFile($file->getRealPath(), $file->getRelativePathname());
        }
        $zip->close();

        return $output;
    }

    /** @return array{slug:string,name:string} */
    public function install(string $zipPath, bool $force = false): array
    {
        if (! is_file($zipPath)) {
            throw new RuntimeException("Zip tak ditemukan: {$zipPath}.");
        }

        $zip = new ZipArchive;
        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException('Gagal membuka zip.');
        }

        try {
            $manifestRaw = $zip->getFromName('manifest.json');
            if ($manifestRaw === false) {
                throw new RuntimeException('Zip tak punya manifest.json di root.');
            }
            $manifest = json_decode($manifestRaw, true) ?: [];

            if (($manifest['kind'] ?? null) !== 'theme') {
                throw new RuntimeException("Bukan paket tema (manifest.kind harus 'theme').");
            }
            $slug = $manifest['slug'] ?? '';
            if (! preg_match(self::SLUG_PATTERN, $slug)) {
                throw new RuntimeException('Manifest tak punya slug valid.');
            }

            // Guard zip-slip: tolak entri dgn path traversal / absolut sebelum extract.
            for ($i = 0; $i < $zip->numFiles; $i++) {
                $name = $zip->getNameIndex($i);
                if (str_contains($name, '..') || str_starts_with($name, '/')) {
                    throw new RuntimeException("Entri zip tak aman: {$name}.");
                }
            }

            $target = "{$this->themesDir}/{$slug}";
            if (is_dir($target) && ! $force) {
                throw new RuntimeException("Tema '{$slug}' sudah terpasang (pakai --force untuk timpa).");
            }
            if (is_dir($target)) {
                File::deleteDirectory($target);
            }
            File::ensureDirectoryExists($target);
            $zip->extractTo($target);

            return ['slug' => $slug, 'name' => $manifest['name'] ?? $slug];
        } finally {
            $zip->close();
        }
    }

    public function uninstall(string $slug): void
    {
        if (! preg_match(self::SLUG_PATTERN, $slug)) {
            throw new RuntimeException("Slug tema tak valid: {$slug}.");
        }
        $dir = "{$this->themesDir}/{$slug}";
        if (! is_dir($dir)) {
            throw new RuntimeException("Tema '{$slug}' tak terpasang.");
        }
        File::deleteDirectory($dir);
    }
}
