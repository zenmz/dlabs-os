<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\PackageRepoGuard;
use App\Support\PluginPackager;
use App\Support\ProtectedPackage;
use App\Support\WidgetLayout;
use App\Support\WindowLayout;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Artisan;

class WidgetUninstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'widget:uninstall {slug : Slug widget yang mau dicopot}
        {--force : Lewati konfirmasi}
        {--purge : Sekalian rollback migrasi widget ini (DROP tabel — destruktif, data hilang)}
        {--no-rebuild : Lewati rebuild otomatis (build/reload)}
        {--discard-repo : Hapus walau folder paket punya kerja git yang belum di-push}';

    protected $description = 'Copot widget terpasang dari instalasi ini (hapus folder paketnya)';

    public function handle(PluginPackager $packager): int
    {
        $slug = $this->argument('slug');
        $manifestPath = $this->findManifestPath($slug);

        if (! $manifestPath) {
            $this->error("Widget \"{$slug}\" tidak terpasang (manifest.json tidak ada di widgets/*).");

            return self::FAILURE;
        }

        $packageDir = dirname($manifestPath);

        // Cek proteksi SEBELUM menyentuh apa pun — aturan yang sama dengan plugin.
        if (ProtectedPackage::fromManifestPath($manifestPath)) {
            $this->error(ProtectedPackage::reason($slug));

            return self::FAILURE;
        }

        // Folder paket boleh jadi clone repo paketnya sendiri; yang belum di-push
        // tak bisa dipulihkan sesudah direktorinya hilang.
        if (! $this->option('discard-repo') && $pending = PackageRepoGuard::pendingWork($packageDir)) {
            $this->error(PackageRepoGuard::reason($slug, $packageDir, $pending));

            return self::FAILURE;
        }

        $manifest = json_decode((string) file_get_contents($manifestPath), true);
        $migrationsDir = is_dir("{$packageDir}/database/migrations") ? "{$packageDir}/database/migrations" : null;
        $hasDaemon = is_array($manifest) && ! empty($manifest['daemon']);

        $this->warn("Akan menghapus folder paket: {$packageDir}");
        if ($hasDaemon) {
            $this->line("  termasuk daemon (+ launchd + artefak storage/daemons/{$slug})");
        }

        if (! $this->option('force') && ! $this->confirm("Lanjut copot widget \"{$slug}\"?", false)) {
            $this->line('Dibatalkan.');

            return self::SUCCESS;
        }

        // Rollback migrasi HARUS sebelum hapus file (butuh down() dari file migrasi).
        if ($migrationsDir) {
            $rel = str_replace(base_path().'/', '', $migrationsDir);
            if ($this->option('purge')) {
                $this->warn("Rollback migrasi (DROP tabel): {$rel}");
                Artisan::call('migrate:reset', ['--path' => $rel, '--force' => true], $this->output);
            } else {
                $this->warn('Widget ini punya migrasi — tabel TIDAK di-drop. Pakai --purge untuk drop, atau manual:');
                $this->line("  php artisan migrate:reset --path={$rel} --force");
            }
        }

        $packager->remove($packageDir);

        // Pangkas entry posisi grid widget ini dari Setting widget_layout supaya
        // tak jadi entry yatim di DB (frontend sendiri sudah abaikan entry milik
        // surface yang tak ada, tapi biar DB ikut bersih).
        if (WidgetLayout::remove($slug)) {
            $this->line("Entry posisi grid widget \"{$slug}\" dihapus dari layout.");
        }

        // Widget bisa juga membuka window (mis. metrics → System Monitor) —
        // pangkas entry window-nya juga dari Setting window_layout.
        if (WindowLayout::remove($slug)) {
            $this->line("Window milik widget \"{$slug}\" dihapus dari layout.");
        }

        // Daemon: lepas dari launchd + hapus plist & artefak (--purge). Source-nya sudah
        // ikut terhapus bersama folder paket. daemon:sync jalan SETELAH manifest hilang →
        // daemon ini jadi "orphan" di mata discover(), sweep-nya yang melepas.
        if ($hasDaemon) {
            Artisan::call('daemon:sync', ['--slug' => $slug, '--purge' => true], $this->output);
        }

        $this->info("Widget \"{$slug}\" berhasil dicopot.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild dilewati (--no-rebuild). Jalankan saat siap: composer dump-autoload && npm run build && php artisan octane:reload');

            return self::SUCCESS;
        }

        return $this->runRebuild() ? self::SUCCESS : self::FAILURE;
    }

    private function findManifestPath(string $slug): ?string
    {
        foreach (glob(base_path('widgets/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (is_array($manifest) && ($manifest['slug'] ?? null) === $slug) {
                return $path;
            }
        }

        return null;
    }
}
