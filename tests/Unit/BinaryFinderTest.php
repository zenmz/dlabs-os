<?php

namespace Tests\Unit;

use App\Support\BinaryFinder;
use PHPUnit\Framework\TestCase;

class BinaryFinderTest extends TestCase
{
    /**
     * Perkakas yang ADA harus ketemu. Ini yang membedakannya dari `sh -c 'command -v …'`,
     * yang di Windows selalu gagal dan karena itu melaporkan "tak ada" untuk apa pun.
     */
    public function test_menemukan_perkakas_yang_ada_di_path(): void
    {
        $path = BinaryFinder::diPath(PHP_OS_FAMILY === 'Windows' ? 'cmd' : 'sh');

        $this->assertNotNull($path, 'Perkakas dasar OS ini tak ketemu — pemindaian PATH-nya yang salah.');
        $this->assertFileExists($path);
    }

    public function test_perkakas_yang_tak_ada_mengembalikan_null(): void
    {
        $this->assertNull(BinaryFinder::diPath('perkakas-yang-pasti-tak-ada-'.getmypid()));
        $this->assertFalse(BinaryFinder::ada('perkakas-yang-pasti-tak-ada-'.getmypid()));
    }

    /**
     * PATH dipecah dengan PATH_SEPARATOR, bukan `:` — di Windows pemisahnya `;`, dan huruf
     * drive (`C:\…`) sudah memuat titik dua. Memecah dengan `:` di sana membelah tiap entri
     * jadi potongan yang tak menunjuk folder mana pun.
     */
    public function test_path_dipecah_dengan_pemisah_milik_os(): void
    {
        $asli = getenv('PATH');
        $dir = sys_get_temp_dir();

        try {
            putenv('PATH='.implode(PATH_SEPARATOR, ['/folder-yang-tak-ada-1', $dir]));

            $nama = 'binaryfinder-uji-'.getmypid().(PHP_OS_FAMILY === 'Windows' ? '.cmd' : '');
            $berkas = rtrim($dir, '/\\').DIRECTORY_SEPARATOR.$nama;

            file_put_contents($berkas, '');
            chmod($berkas, 0755);

            $cari = PHP_OS_FAMILY === 'Windows' ? basename($nama, '.cmd') : $nama;

            $this->assertSame($berkas, BinaryFinder::diPath($cari));
        } finally {
            @unlink($berkas ?? '');
            putenv('PATH='.$asli);
        }
    }
}
