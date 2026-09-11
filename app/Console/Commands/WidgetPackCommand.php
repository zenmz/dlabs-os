<?php

namespace App\Console\Commands;

use App\Support\PluginPackager;
use Illuminate\Console\Command;

class WidgetPackCommand extends Command
{
    protected $signature = 'widget:pack {slug : Slug widget, sesuai manifest.json} {--output= : Path file .zip tujuan}';

    protected $description = 'Bungkus satu widget jadi file .zip yang bisa di-install ke instalasi lain';

    public function handle(PluginPackager $packager): int
    {
        $slug = $this->argument('slug');
        $packageDir = $this->findPackageDir($slug);

        if (! $packageDir) {
            $this->error("Widget dengan slug \"{$slug}\" tidak ditemukan (manifest.json tidak ada).");

            return self::FAILURE;
        }

        // README paket = dokumen tunggal detail widget (docs kernel cuma pointer ke sini). Non-fatal.
        if (! is_file("{$packageDir}/README.md")) {
            $this->warn("Widget \"{$slug}\" belum punya README paket ({$packageDir}/README.md). "
                .'Docs kernel tak mengenumerasi widget — detailnya harusnya di README paket ini (pola: stubs/package-readme.md).');
        }

        $output = $this->option('output') ?: storage_path("app/widget-exports/{$slug}.zip");
        @mkdir(dirname($output), 0755, true);

        $packager->export($packageDir, $output);

        $this->info("Widget \"{$slug}\" berhasil di-pack ke: {$output}");
        $this->line('Kirim file zip ini ke instalasi tujuan, lalu jalankan: php artisan widget:install '.$output);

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
