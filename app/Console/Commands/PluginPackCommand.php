<?php

namespace App\Console\Commands;

use App\Support\PluginPackager;
use Illuminate\Console\Command;

class PluginPackCommand extends Command
{
    protected $signature = 'plugin:pack {slug : Plugin slug, as in manifest.json} {--output= : Destination .zip path}';

    protected $description = 'Pack a plugin into a .zip that can be installed on another installation';

    public function handle(PluginPackager $packager): int
    {
        $slug = $this->argument('slug');
        $manifestPath = $this->findManifestPath($slug);

        if (! $manifestPath) {
            $this->error("Plugin with slug \"{$slug}\" not found (manifest.json missing).");

            return self::FAILURE;
        }

        $packageDir = dirname($manifestPath);

        if (! is_dir("{$packageDir}/frontend")) {
            $this->error("Frontend folder not found: {$packageDir}/frontend");

            return self::FAILURE;
        }

        // Non-fatal: only a reminder not to ship a package without its docs.
        if (! is_file("{$packageDir}/README.md")) {
            $this->warn("Plugin \"{$slug}\" has no package README ({$packageDir}/README.md). "
                .'Kernel docs do not enumerate plugins — details belong in this package README (pattern: stubs/package-readme.md).');
        }

        $output = $this->option('output') ?: storage_path("app/plugin-exports/{$slug}.zip");
        @mkdir(dirname($output), 0755, true);

        $packager->export($packageDir, $output);

        $this->info("Plugin \"{$slug}\" packed to: {$output}");
        $this->line('Send this zip to the target installation, then run: php artisan plugin:install '.$output);

        return self::SUCCESS;
    }

    private function findManifestPath(string $slug): ?string
    {
        foreach (glob(base_path('plugins/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (is_array($manifest) && ($manifest['slug'] ?? null) === $slug) {
                return $path;
            }
        }

        return null;
    }
}
