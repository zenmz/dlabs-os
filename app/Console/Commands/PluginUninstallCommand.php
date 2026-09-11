<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\RunsPluginLifecycle;
use App\Support\DesktopIcons;
use App\Support\DockOrder;
use App\Support\PackageRepoGuard;
use App\Support\PluginPackager;
use App\Support\PluginProvisioner;
use App\Support\ProtectedPackage;
use App\Support\WindowLayout;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Artisan;

class PluginUninstallCommand extends Command
{
    use RunsPluginLifecycle;

    protected $signature = 'plugin:uninstall {slug : Slug plugin yang mau dicopot}
        {--force : Lewati konfirmasi}
        {--purge : Sekalian rollback migrasi plugin ini (DROP tabel — destruktif, data hilang)}
        {--no-rebuild : Lewati rebuild otomatis (build/reload)}
        {--discard-repo : Hapus walau folder paket punya kerja git yang belum di-push}';

    protected $description = 'Copot plugin terpasang dari instalasi ini (hapus folder paketnya)';

    public function handle(PluginPackager $packager, PluginProvisioner $provisioner): int
    {
        $slug = $this->argument('slug');
        $manifestPath = $this->findManifestPath($slug);

        if (! $manifestPath) {
            $this->error("Plugin \"{$slug}\" tidak terpasang (manifest.json tidak ada di plugins/*).");

            return self::FAILURE;
        }

        // Cek proteksi SEBELUM menyentuh apa pun (migrasi, teardown, hapus file).
        if (ProtectedPackage::fromManifestPath($manifestPath)) {
            $this->error(ProtectedPackage::reason($slug));

            return self::FAILURE;
        }

        $packageDir = dirname($manifestPath);

        // Folder paket boleh jadi clone repo paketnya sendiri; yang belum di-push
        // tak bisa dipulihkan sesudah direktorinya hilang.
        if (! $this->option('discard-repo') && $pending = PackageRepoGuard::pendingWork($packageDir)) {
            $this->error(PackageRepoGuard::reason($slug, $packageDir, $pending));

            return self::FAILURE;
        }

        $migrationsDir = is_dir("{$packageDir}/database/migrations") ? "{$packageDir}/database/migrations" : null;

        $this->warn("Akan menghapus folder paket: {$packageDir}");

        if (! $this->option('force') && ! $this->confirm("Lanjut copot plugin \"{$slug}\"?", false)) {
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
                $this->warn('Plugin ini punya migrasi — tabel TIDAK di-drop. Pakai --purge untuk drop, atau manual:');
                $this->line("  php artisan migrate:reset --path={$rel} --force");
            }
        }

        // Teardown prasyarat OS HARUS sebelum remove() — script teardown ada di folder plugin
        // yang akan terhapus. No-op kalau plugin tak deklarasikan teardown.
        if ($provisioner->teardown($slug)) {
            $this->line("Teardown prasyarat plugin \"{$slug}\" dijalankan.");
        }

        $packager->remove($packageDir);

        // Pangkas slug dari urutan dock supaya tak jadi slug yatim di Setting dock_order
        // (frontend memang mem-filter slug tanpa app, tapi biar DB ikut bersih).
        if (DockOrder::remove($slug)) {
            $this->line("Slug \"{$slug}\" dihapus dari urutan dock.");
        }

        if (DockOrder::removeHidden($slug)) {
            $this->line("Slug \"{$slug}\" dihapus dari daftar dock tersembunyi.");
        }

        if (DesktopIcons::remove($slug)) {
            $this->line("Pintasan desktop milik plugin \"{$slug}\" dihapus.");
        }

        // Pangkas window plugin ini dari Setting window_layout supaya tak jadi
        // entry yatim (window sudah tak bisa dimuat lagi — pluginnya hilang).
        if (WindowLayout::remove($slug)) {
            $this->line("Window milik plugin \"{$slug}\" dihapus dari layout.");
        }

        $this->info("Plugin \"{$slug}\" berhasil dicopot.");

        if ($this->option('no-rebuild')) {
            $this->newLine();
            $this->warn('Rebuild dilewati (--no-rebuild). Jalankan manual saat siap: composer dump-autoload && npm run build && php artisan octane:reload');

            return self::SUCCESS;
        }

        return $this->runRebuild() ? self::SUCCESS : self::FAILURE;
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
