<?php

namespace App\Support;

use FilesystemIterator;
use RecursiveCallbackFilterIterator;
use RecursiveDirectoryIterator;
use RecursiveIteratorIterator;
use RuntimeException;
use ZipArchive;

/**
 * Bungkus/bongkar satu paket (plugin dock atau widget) jadi file .zip yang bisa
 * dipindah ke instalasi lain. Isi zip = isi folder paket apa adanya: manifest.json
 * di akar, PHP datar, frontend/, dan daemon/{slugDaemon}/ kalau ada.
 *
 * Bentuk LAMA (backend/{Nama}/ + frontend/ + daemon/) masih diterima saat import —
 * paket yang sudah beredar tak boleh mati begitu bentuknya berubah.
 */
class PluginPackager
{
    /**
     * Tidak pernah ikut ke dalam .zip. `.git` yang utama: folder paket di mesin
     * pengembang adalah clone dari repo paketnya sendiri, jadi membungkusnya apa
     * adanya mengirim seluruh riwayat internal paket ke tiap penerima.
     * `SKIP_DOTS` hanya membuang `.` dan `..`, bukan berkas titik.
     */
    private const TAK_IKUT_DIBUNGKUS = ['.git', 'node_modules', '.DS_Store'];

    /**
     * Bungkus folder paket (plugins/{Nama} atau widgets/{Nama}) apa adanya.
     *
     * Artefak build TIDAK ikut: yang tracked hanya source, dan binary/venv/socket
     * hidup di storage/daemons/ lalu di-rebuild saat install (lihat DaemonManager).
     */
    public function export(string $packageDir, string $outputZipPath): void
    {
        if (! is_file($packageDir.'/manifest.json')) {
            throw new RuntimeException("Bukan folder paket (manifest.json tak ada): {$packageDir}");
        }

        $zip = new ZipArchive;

        if ($zip->open($outputZipPath, ZipArchive::CREATE | ZipArchive::OVERWRITE) !== true) {
            throw new RuntimeException("Tidak bisa membuat file zip di {$outputZipPath}");
        }

        $this->addDirectory($zip, $packageDir, '');

        $zip->close();
    }

    /**
     * @param  string  $packagesDir  root paket tujuan (base_path('plugins') atau base_path('widgets')).
     * @param  bool  $requireBackend  true (plugin): paket wajib menyatakan nama foldernya.
     * @param  string|null  $kernelVersion  versi kernel terpasang (config('workspace.kernel_version')).
     *                                      Kalau diisi & manifest punya compat.min_kernel yang lebih
     *                                      baru → paket ditolak sebelum menyalin file apa pun.
     * @return array{slug: string, name: string, daemon: bool, version: ?string} info paket
     */
    public function import(string $zipPath, string $packagesDir, bool $force = false, bool $requireBackend = true, ?string $kernelVersion = null): array
    {
        $zip = new ZipArchive;

        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException("Tidak bisa membuka file zip {$zipPath}");
        }

        $manifestJson = $zip->getFromName('manifest.json');

        if ($manifestJson === false) {
            $zip->close();
            throw new RuntimeException('manifest.json tidak ditemukan di dalam zip — bukan paket plugin yang valid.');
        }

        $manifest = json_decode($manifestJson, true);

        if (! is_array($manifest) || ! isset($manifest['slug'])) {
            $zip->close();
            throw new RuntimeException('manifest.json tidak valid (field "slug" tidak ada).');
        }

        // Kompatibilitas kernel — tolak SEBELUM menyalin file apa pun kalau paket butuh kernel
        // lebih baru dari yang terpasang. Manifest tanpa compat = selalu kompatibel (mundur-aman).
        $minKernel = $manifest['compat']['min_kernel'] ?? null;
        if ($kernelVersion !== null && $minKernel !== null && version_compare($kernelVersion, (string) $minKernel, '<')) {
            $zip->close();
            throw new RuntimeException("Paket \"{$manifest['slug']}\" butuh kernel >= {$minKernel}, terpasang {$kernelVersion}. Update kernel dulu.");
        }

        // Batas ATAS juga ditegakkan: paket lama yang menyatakan dirinya tak lagi cocok
        // dengan kernel baru lebih baik ditolak di sini daripada gagal separuh jalan saat
        // runtime (40-package-delivery.md §"Install safety").
        $maxKernel = $manifest['compat']['max_kernel'] ?? null;
        if ($kernelVersion !== null && $maxKernel !== null && version_compare($kernelVersion, (string) $maxKernel, '>')) {
            $zip->close();
            throw new RuntimeException("Paket \"{$manifest['slug']}\" hanya untuk kernel <= {$maxKernel}, terpasang {$kernelVersion}.");
        }

        // Entry berbahaya ditolak sebelum ekstraksi — lihat assertSafeEntries().
        $this->assertSafeEntries($zip);

        $legacyBackendName = $this->findBackendFolderName($zip);
        $folderName = $manifest['backend'] ?? $legacyBackendName;

        if ($requireBackend && ! $folderName) {
            $zip->close();
            throw new RuntimeException('Paket tak menyatakan nama foldernya: manifest.backend kosong dan tak ada folder backend/{Nama} di dalam zip.');
        }

        $folderName ??= $this->studly($manifest['slug']);
        $this->assertSafeFolderName((string) $folderName, (string) $manifest['slug'], $zip);
        $target = $packagesDir.'/'.$folderName;

        if (! $force && is_dir($target)) {
            $zip->close();
            throw new RuntimeException("Paket \"{$manifest['slug']}\" sudah terpasang. Pakai --force untuk menimpa.");
        }

        $tmpDir = sys_get_temp_dir().'/plugin-import-'.uniqid();
        mkdir($tmpDir, 0755, true);
        $zip->extractTo($tmpDir);
        $zip->close();

        // Bentuk lama diratakan di tmp DULU, jadi sisa fungsi ini cuma tahu satu bentuk.
        if ($legacyBackendName !== null) {
            $this->flattenLegacyLayout($tmpDir, $legacyBackendName, $manifest['slug']);
        }

        if (! is_dir($tmpDir.'/frontend')) {
            $this->removeDirectory($tmpDir);
            throw new RuntimeException('Isi paket tidak lengkap: frontend tidak ada di dalam zip.');
        }

        $hasDaemon = is_dir($tmpDir.'/daemon');

        // Transaksi install: paket lama dicadangkan dulu, baru yang baru dipindahkan;
        // gagal di titik mana pun mengembalikan keadaan semula. Hapus-lalu-salin tanpa
        // cadangan berisiko — gagal di tengah (disk penuh, zip rusak, proses mati)
        // berarti paket lama HILANG tanpa jalan pulang.
        $backup = null;
        $tersentuh = false;

        try {
            if (is_dir($target)) {
                $backup = $target.'.bak-'.uniqid();
                if (! @rename($target, $backup)) {
                    $backup = null;
                    throw new RuntimeException("Gagal mencadangkan versi terpasang: {$target}");
                }
            }

            if (! is_dir($packagesDir) && ! mkdir($packagesDir, 0755, true) && ! is_dir($packagesDir)) {
                throw new RuntimeException("Gagal menyiapkan direktori tujuan: {$packagesDir}");
            }

            // rename() dalam satu filesystem itu atomik; kalau lintas-filesystem
            // (tmpdir beda mount dari project) jatuh ke salin-lalu-hapus.
            $tersentuh = true;
            if (! @rename($tmpDir, $target)) {
                $this->copyDirectory($tmpDir, $target);
                $this->removeDirectory($tmpDir);
            }
        } catch (\Throwable $e) {
            // HANYA target yang benar-benar sudah kita tulisi yang dibersihkan.
            // Gagal SEBELUM pencadangan berarti paket lama masih di tempatnya —
            // menghapusnya di sini justru menghancurkan yang sedang diselamatkan.
            if ($tersentuh) {
                $this->removeDirectory($target);
            }
            if ($backup !== null) {
                rename($backup, $target);
            }
            $this->removeDirectory($tmpDir);

            throw new RuntimeException("Install \"{$manifest['slug']}\" dibatalkan, versi sebelumnya dikembalikan: ".$e->getMessage(), 0, $e);
        }

        // Sukses — cadangan baru dibuang di sini, bukan sebelumnya.
        if ($backup !== null) {
            $this->removeDirectory($backup);
        }

        $this->removeDirectory($tmpDir);

        return [
            'slug' => $manifest['slug'],
            'name' => $manifest['name'] ?? $manifest['slug'],
            'daemon' => $hasDaemon,
            'version' => $manifest['version'] ?? null,
        ];
    }

    /**
     * Copot paket terpasang: hapus folder paket.
     * Tidak menyentuh DB — rollback migrasi (kalau diminta) adalah tanggung jawab
     * pemanggil (command), dan harus dilakukan SEBELUM remove() karena file down()
     * migrasi ikut terhapus di sini.
     */
    public function remove(string $packageDir): bool
    {
        if (! is_dir($packageDir)) {
            return false;
        }

        $this->removeDirectory($packageDir);

        return true;
    }

    /**
     * Ratakan bentuk lama di direktori ekstraksi: backend/{Nama}/* naik ke akar, dan
     * daemon/ (yang dulu tunggal & ber-slug paket) turun jadi daemon/{slug}/.
     *
     * Hanya dipanggil untuk zip yang memang bentuk lama, jadi daemon/ di sini pasti
     * datar — tak ada tebakan bentuk.
     */
    private function flattenLegacyLayout(string $tmpDir, string $backendName, string $slug): void
    {
        $backendDir = $tmpDir.'/backend/'.$backendName;

        foreach (scandir($backendDir) ?: [] as $entry) {
            if ($entry === '.' || $entry === '..') {
                continue;
            }
            rename($backendDir.'/'.$entry, $tmpDir.'/'.$entry);
        }

        $this->removeDirectory($tmpDir.'/backend');

        if (is_dir($tmpDir.'/daemon')) {
            $staging = $tmpDir.'/daemon-'.uniqid();
            rename($tmpDir.'/daemon', $staging);
            mkdir($tmpDir.'/daemon', 0755, true);
            rename($staging, $tmpDir.'/daemon/'.$slug);
        }
    }

    private function studly(string $slug): string
    {
        return str_replace(' ', '', ucwords(str_replace(['-', '_'], ' ', $slug)));
    }

    /**
     * Nama folder tujuan berasal dari `manifest.backend` — field yang dikuasai PENGIRIM,
     * sementara `assertSafeEntries()` hanya memeriksa nama entry di dalam zip. Tanpa
     * pemeriksaan di sini, `"backend": "../../app"` menulis di luar `plugins/`, dan
     * `"backend": "DChat"` dengan slug tak berbahaya menimpa paket lain.
     *
     * Folder diikat ke slug (huruf besar-kecil & tanda hubung diabaikan) karena namespace
     * PSR-4 memang diturunkan dari nama folder: folder yang tak sesuai slug adalah paket
     * yang menyamar, bukan varian penamaan.
     */
    private function assertSafeFolderName(string $folderName, string $slug, ZipArchive $zip): void
    {
        $sah = preg_match('/^[A-Za-z][A-Za-z0-9]*$/', $folderName) === 1
            && strtolower($folderName) === strtolower(str_replace(['-', '_'], '', $slug));

        if (! $sah) {
            $zip->close();
            throw new RuntimeException("Nama folder paket \"{$folderName}\" tidak sah untuk slug \"{$slug}\" — ditolak.");
        }
    }

    /**
     * Tolak entry zip yang bisa menulis di luar direktori ekstraksi.
     *
     * `ZipArchive::extractTo()` TIDAK bisa diandalkan sebagai satu-satunya penjaga:
     * ia tak menolak symlink, dan perilakunya terhadap nama aneh bergantung versi
     * libzip. Paket datang dari jaringan (mirror/peer), jadi pemeriksaannya
     * dilakukan sendiri dan fail-closed (05-design-invariants.md §9).
     */
    private function assertSafeEntries(ZipArchive $zip): void
    {
        for ($i = 0; $i < $zip->numFiles; $i++) {
            $stat = $zip->statIndex($i);
            $name = (string) ($stat['name'] ?? '');

            if ($name === '') {
                throw new RuntimeException('Zip memuat entry tanpa nama — ditolak.');
            }

            if (str_starts_with($name, '/') || preg_match('#^[a-zA-Z]:[\\\\/]#', $name)) {
                throw new RuntimeException("Zip memuat path absolut ({$name}) — ditolak.");
            }

            if (str_contains($name, '\\') || in_array('..', explode('/', $name), true)) {
                throw new RuntimeException("Zip memuat path traversal ({$name}) — ditolak.");
            }

            // Symlink: bit S_IFLNK di atribut eksternal (unix, digeser 16 bit).
            $attr = ($zip->getExternalAttributesIndex($i, $opsys, $attrs) && $opsys === ZipArchive::OPSYS_UNIX)
                ? ($attrs >> 16)
                : 0;

            if (($attr & 0xA000) === 0xA000) {
                throw new RuntimeException("Zip memuat symlink ({$name}) — ditolak, target symlink bisa menunjuk ke luar paket.");
            }
        }
    }

    private function findBackendFolderName(ZipArchive $zip): ?string
    {
        for ($i = 0; $i < $zip->numFiles; $i++) {
            $name = $zip->getNameIndex($i);

            if (preg_match('#^backend/([^/]+)/#', $name, $matches)) {
                return $matches[1];
            }
        }

        return null;
    }

    private function addDirectory(ZipArchive $zip, string $sourceDir, string $zipPrefix): void
    {
        $sourceDir = rtrim($sourceDir, '/'.DIRECTORY_SEPARATOR);
        $iterator = new RecursiveIteratorIterator(
            new RecursiveCallbackFilterIterator(
                new RecursiveDirectoryIterator($sourceDir, FilesystemIterator::SKIP_DOTS),
                fn ($item) => ! in_array($item->getFilename(), self::TAK_IKUT_DIBUNGKUS, true),
            ),
            RecursiveIteratorIterator::SELF_FIRST,
        );

        foreach ($iterator as $item) {
            // ZIP mewajibkan '/' sebagai pemisah, sedangkan getPathname() memberi '\' di Windows.
            // Entry berbackslash tetap tersimpan, tapi jadi SATU nama berisi backslash — paketnya
            // lolos dibuat lalu gagal dipasang di mesin mana pun, termasuk yang membuatnya.
            $inside = strtr(substr($item->getPathname(), strlen($sourceDir) + 1), [DIRECTORY_SEPARATOR => '/']);
            // Prefix kosong = isi paket duduk di akar zip; menambah '/' di depan
            // akan bikin entry berpath absolut, yang ditolak assertSafeEntries().
            $relative = $zipPrefix === '' ? $inside : $zipPrefix.'/'.$inside;

            if ($item->isDir()) {
                $zip->addEmptyDir($relative);
            } else {
                $zip->addFile($item->getPathname(), $relative);
            }
        }
    }

    private function copyDirectory(string $source, string $destination): void
    {
        if (! is_dir($source)) {
            throw new RuntimeException("Sumber tidak ditemukan: {$source}");
        }

        mkdir($destination, 0755, true);

        $iterator = new RecursiveIteratorIterator(
            new RecursiveDirectoryIterator($source, FilesystemIterator::SKIP_DOTS),
            RecursiveIteratorIterator::SELF_FIRST,
        );

        foreach ($iterator as $item) {
            $target = $destination.'/'.substr($item->getPathname(), strlen($source) + 1);

            if ($item->isDir()) {
                mkdir($target, 0755, true);
            } else {
                copy($item->getPathname(), $target);
            }
        }
    }

    private function removeDirectory(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }

        $iterator = new RecursiveIteratorIterator(
            new RecursiveDirectoryIterator($dir, FilesystemIterator::SKIP_DOTS),
            RecursiveIteratorIterator::CHILD_FIRST,
        );

        foreach ($iterator as $item) {
            $item->isDir() ? rmdir($item->getPathname()) : unlink($item->getPathname());
        }

        rmdir($dir);
    }
}
