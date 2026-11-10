<?php

namespace Tests\Feature;

use Symfony\Component\Finder\Finder;
use Tests\TestCase;

/**
 * Penjaga pola yang benar di POSIX tapi diam-diam salah di Windows.
 *
 * Dua pola yang sudah pernah menggigit di repo ini, dan keduanya tidak memunculkan
 * kegagalan yang menunjuk sebabnya:
 *
 * - `exec('rm -rf …')` — Windows tak punya `rm`, jadi perintahnya gagal tanpa suara
 *   ("'rm' is not recognized…") dan folder uji menumpuk sampai test berikutnya ikut
 *   terganggu. Penggantinya `hapusFolderTes()` di tests/Pest.php.
 * - `exec("cd {$dir} && …")` — di `cmd.exe`, `cd` TANPA `/d` tidak pindah drive. Folder
 *   fixture di `C:\Temp` tak pernah jadi cwd kalau repo ada di `D:`, jadi perintahnya
 *   jalan di repo server ini sendiri — sempat melahirkan commit liar di repo core.
 *   Penggantinya `jalankanDiFolder()` / `barisAkhirDiFolder()`.
 * - `sh -c 'command -v …'` — `command -v` hanya ada di shell POSIX; di Windows
 *   `Process::run()` lewat `cmd.exe` dan selalu gagal, sehingga perkakas yang ADA
 *   terbaca sebagai tidak ada. Penggantinya `App\Support\BinaryFinder`.
 *
 * JANGKAUANNYA CORE SAJA (`app/`, `tests/`). Test milik paket tinggal di repo paketnya
 * masing-masing (ADR-013), jadi berkas ini tak bisa — dan tak boleh — menegakkan aturan
 * di sana; per 2026-09-13 DCode, DWallet, dan DWebEnv masih memuat pola-pola itu.
 */
class CrossOsConventionTest extends TestCase
{
    public function test_test_core_tak_memanggil_perintah_posix_lewat_shell(): void
    {
        $pelanggaran = [];

        foreach ($this->berkas(base_path('tests'), '*.php') as $file) {
            // tests/Pest.php justru yang MENJELASKAN pola-pola ini di docblock helpernya.
            if ($file->getFilename() === 'Pest.php') {
                continue;
            }

            foreach ($this->baris($file->getRealPath()) as $n => $baris) {
                if ($this->komentar($baris)) {
                    continue;
                }

                if (preg_match('/\b(exec|shell_exec|passthru|system)\s*\(\s*[\'"](rm -rf|cd )/', $baris)
                    || preg_match('/\b(exec|shell_exec|passthru|system)\s*\(\s*[\'"]cd [\'"]/', $baris)) {
                    $pelanggaran[] = $file->getRelativePathname().':'.($n + 1).'  '.trim($baris);
                }
            }
        }

        $this->assertSame([], $pelanggaran, "Pola shell POSIX di test core — pakai hapusFolderTes()/jalankanDiFolder() dari tests/Pest.php:\n".implode("\n", $pelanggaran));
    }

    public function test_core_tak_mencari_perkakas_lewat_command_v(): void
    {
        $pelanggaran = [];

        foreach ($this->berkas(base_path('app'), '*.php') as $file) {
            foreach ($this->baris($file->getRealPath()) as $n => $baris) {
                if ($this->komentar($baris)) {
                    continue;
                }

                if (str_contains($baris, 'command -v')) {
                    $pelanggaran[] = $file->getRelativePathname().':'.($n + 1).'  '.trim($baris);
                }
            }
        }

        $this->assertSame([], $pelanggaran, "`command -v` hanya ada di shell POSIX — pakai App\\Support\\BinaryFinder:\n".implode("\n", $pelanggaran));
    }

    public function test_core_tak_menggabungkan_path_dengan_titik_dua(): void
    {
        $pelanggaran = [];

        foreach ($this->berkas(base_path('app'), '*.php') as $file) {
            foreach ($this->baris($file->getRealPath()) as $n => $baris) {
                if ($this->komentar($baris)) {
                    continue;
                }

                if (preg_match('/implode\s*\(\s*[\'"]:\s*[\'"]\s*,/', $baris)) {
                    $pelanggaran[] = $file->getRelativePathname().':'.($n + 1).'  '.trim($baris);
                }
            }
        }

        $this->assertSame([], $pelanggaran, "Penggabungan PATH wajib memakai PATH_SEPARATOR, bukan ':' (merusak huruf drive Windows C:\\):\n".implode("\n", $pelanggaran));
    }

    /**
     * Baris komentar dilewati. Aturan seperti ini selalu perlu DIJELASKAN, dan
     * penjelasannya mau tak mau menyebut pola yang dilarang — penjaga yang membaca
     * komentar akan menandai dokumentasinya sendiri sebagai pelanggaran.
     */
    private function komentar(string $baris): bool
    {
        $bersih = ltrim($baris);

        return $bersih === ''
            || str_starts_with($bersih, '//')
            || str_starts_with($bersih, '*')
            || str_starts_with($bersih, '/*')
            || str_starts_with($bersih, '#');
    }

    private function berkas(string $dir, string $pola): Finder
    {
        return (new Finder)->files()->in($dir)->name($pola);
    }

    /** @return list<string> */
    private function baris(string $path): array
    {
        return preg_split('/\R/', (string) file_get_contents($path)) ?: [];
    }
}
