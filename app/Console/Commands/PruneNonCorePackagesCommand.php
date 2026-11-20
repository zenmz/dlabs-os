<?php

namespace App\Console\Commands;

use App\Support\ProtectedPackage;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\File;

/** Runs before `npm run build` and `daemon:build` in the Docker pipeline, since both scan package directories. */
class PruneNonCorePackagesCommand extends Command
{
    protected $signature = 'package:prune-noncore
        {--dry-run : Report only, delete nothing}';

    protected $description = 'Remove non-core plugins and widgets from the source tree (marker: "protected": true)';

    public function handle(): int
    {
        $dry = (bool) $this->option('dry-run');
        $dibuang = 0;

        foreach (['plugins', 'widgets'] as $jenis) {
            $akar = base_path($jenis);

            if (! is_dir($akar)) {
                continue;
            }

            foreach (File::directories($akar) as $dir) {
                if (ProtectedPackage::fromManifestPath($dir.'/manifest.json')) {
                    continue;
                }

                $nama = basename($dir);
                $this->line("  <comment>{$jenis}/{$nama}</comment>: ".($dry ? 'would remove' : 'removed'));
                $dibuang++;

                // Daemon artifacts too: the package provider may have written storage/daemons/{slug} during artisan boot.
                $runtime = $this->runtimeDaemon($dir.'/manifest.json');

                if (! $dry) {
                    File::deleteDirectory($dir);

                    foreach ($runtime as $slugDaemon) {
                        File::deleteDirectory(storage_path("daemons/{$slugDaemon}"));
                    }
                }
            }
        }

        $this->info($dibuang === 0
            ? 'No non-core packages — the source tree is already core.'
            : "{$dibuang} non-core packages ".($dry ? 'detected.' : 'removed.'));

        return self::SUCCESS;
    }

    /**
     * Same reading as DaemonManager::discover(): single "daemon" (slug = package slug) and plural "daemons" (each with "name").
     *
     * @return list<string>
     */
    private function runtimeDaemon(string $manifestPath): array
    {
        if (! is_file($manifestPath)) {
            return [];
        }

        $manifest = json_decode((string) file_get_contents($manifestPath), true);

        if (! is_array($manifest)) {
            return [];
        }

        $slug = [];

        if (! empty($manifest['daemon'])) {
            $slug[] = $manifest['slug'] ?? basename(dirname($manifestPath));
        }

        foreach ($manifest['daemons'] ?? [] as $config) {
            if (is_array($config) && ! empty($config['name'])) {
                $slug[] = $config['name'];
            }
        }

        return $slug;
    }
}
