<?php

namespace App\Console\Commands;

use App\Support\PluginPackager;
use Illuminate\Console\Command;

class WidgetPackCommand extends Command
{
    protected $signature = 'widget:pack {slug : Widget slug, as in manifest.json} {--output= : Destination .zip path}';

    protected $description = 'Pack a widget into a .zip that can be installed on another installation';

    public function handle(PluginPackager $packager): int
    {
        $slug = $this->argument('slug');
        $packageDir = $this->findPackageDir($slug);

        if (! $packageDir) {
            $this->error("Widget with slug \"{$slug}\" not found (manifest.json missing).");

            return self::FAILURE;
        }

        // Non-fatal reminder.
        if (! is_file("{$packageDir}/README.md")) {
            $this->warn("Widget \"{$slug}\" has no package README ({$packageDir}/README.md). "
                .'Kernel docs do not enumerate widgets — details belong in this package README (pattern: stubs/package-readme.md).');
        }

        $output = $this->option('output') ?: storage_path("app/widget-exports/{$slug}.zip");
        @mkdir(dirname($output), 0755, true);

        $packager->export($packageDir, $output);

        $this->info("Widget \"{$slug}\" packed to: {$output}");
        $this->line('Send this zip to the target installation, then run: php artisan widget:install '.$output);

        return self::SUCCESS;
    }

    private function findPackageDir(string $slug): ?string
    {
        foreach (glob(base_path('widgets/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (is_array($manifest) && ($manifest['slug'] ?? null) === $slug) {
                return dirname($path);
            }
        }

        return null;
    }
}
