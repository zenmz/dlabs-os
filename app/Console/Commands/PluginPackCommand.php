<?php

namespace App\Console\Commands;

use App\Support\PluginPackager;
use Illuminate\Console\Command;

class PluginPackCommand extends Command
{
    protected $signature = 'plugin:pack {slug : Slug plugin, sesuai manifest.json} {--output= : Path file .zip tujuan}';

    protected $description = 'Bungkus satu plugin jadi file .zip yang bisa di-install ke instalasi lain';

    public function handle(PluginPackager $packager): int
    {
        $slug = $this->argument('slug');
        $manifestPath = $this->findManifestPath($slug);

        if (! $manifestPath) {
            $this->error("Plugin dengan slug \"{$slug}\" tidak ditemukan (manifest.json tidak ada).");

            return self::FAILURE;
        }

        $packageDir = dirname($manifestPath);

        if (! is_dir("{$packageDir}/frontend")) {
            $this->error("Folder frontend tidak ditemukan: {$packageDir}/frontend");

            return self::FAILURE;
        }

        // README paket = dokumen tunggal detail plugin (katalog docs kernel cuma pointer ke sini).
        // Non-fatal: cuma ingatkan supaya paket tak berpindah tanpa dokumennya.
        if (! is_file("{$packageDir}/README.md")) {
            $this->warn("Plugin \"{$slug}\" belum punya README paket ({$packageDir}/README.md). "
                .'Docs kernel tak mengenumerasi plugin — detailnya harusnya di README paket ini (pola: stubs/package-readme.md).');
        }

        $output = $this->option('output') ?: storage_path("app/plugin-exports/{$slug}.zip");
        @mkdir(dirname($output), 0755, true);

        $packager->export($packageDir, $output);

        $this->info("Plugin \"{$slug}\" berhasil di-pack ke: {$output}");
        $this->line('Kirim file zip ini ke instalasi tujuan, lalu jalankan: php artisan plugin:install '.$output);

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
