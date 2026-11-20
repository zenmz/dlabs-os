<?php

namespace App\Support;

use Illuminate\Support\Facades\File;
use RuntimeException;
use ZipArchive;

/** Pack/install/uninstall theme packages: a flat resources/themes/{slug}/ folder with manifest.json + theme.css, loaded at runtime via <link>. */
class ThemePackager
{
    private const SLUG_PATTERN = '/^[a-z0-9-]+$/';

    public function __construct(private string $themesDir) {}

    public function pack(string $slug, string $output): string
    {
        $dir = "{$this->themesDir}/{$slug}";
        if (! is_dir($dir)) {
            throw new RuntimeException("Theme '{$slug}' not found in {$dir}.");
        }
        foreach (['manifest.json', 'theme.css'] as $required) {
            if (! is_file("{$dir}/{$required}")) {
                throw new RuntimeException("Theme '{$slug}' has no {$required}.");
            }
        }

        File::ensureDirectoryExists(dirname($output));
        $zip = new ZipArchive;
        if ($zip->open($output, ZipArchive::CREATE | ZipArchive::OVERWRITE) !== true) {
            throw new RuntimeException("Failed to create zip at {$output}.");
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
            throw new RuntimeException("Zip not found: {$zipPath}.");
        }

        $zip = new ZipArchive;
        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException('Failed to open zip.');
        }

        try {
            $manifestRaw = $zip->getFromName('manifest.json');
            if ($manifestRaw === false) {
                throw new RuntimeException('Zip has no manifest.json at its root.');
            }
            $manifest = json_decode($manifestRaw, true) ?: [];

            if (($manifest['kind'] ?? null) !== 'theme') {
                throw new RuntimeException("Not a theme package (manifest.kind must be 'theme').");
            }
            $slug = $manifest['slug'] ?? '';
            if (! preg_match(self::SLUG_PATTERN, $slug)) {
                throw new RuntimeException('Manifest has no valid slug.');
            }

            // Zip-slip guard
            for ($i = 0; $i < $zip->numFiles; $i++) {
                $name = $zip->getNameIndex($i);
                if (str_contains($name, '..') || str_starts_with($name, '/')) {
                    throw new RuntimeException("Unsafe zip entry: {$name}.");
                }
            }

            $target = "{$this->themesDir}/{$slug}";
            if (is_dir($target) && ! $force) {
                throw new RuntimeException("Theme '{$slug}' is already installed (use --force to overwrite).");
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
            throw new RuntimeException("Invalid theme slug: {$slug}.");
        }
        $dir = "{$this->themesDir}/{$slug}";
        if (! is_dir($dir)) {
            throw new RuntimeException("Theme '{$slug}' is not installed.");
        }
        File::deleteDirectory($dir);
    }
}
