<?php

namespace Tests\Unit;

use App\Support\BinaryFinder;
use PHPUnit\Framework\TestCase;

class BinaryFinderTest extends TestCase
{
    // Existing tools must be found, unlike `sh -c 'command -v …'` which always fails on Windows.
    public function test_finds_tool_present_on_path(): void
    {
        $path = BinaryFinder::onPath(PHP_OS_FAMILY === 'Windows' ? 'cmd' : 'sh');

        $this->assertNotNull($path, 'A basic OS tool was not found; the PATH scan is wrong.');
        $this->assertFileExists($path);
    }

    public function test_missing_tool_returns_null(): void
    {
        $this->assertNull(BinaryFinder::onPath('perkakas-yang-pasti-tak-ada-'.getmypid()));
        $this->assertFalse(BinaryFinder::exists('perkakas-yang-pasti-tak-ada-'.getmypid()));
    }

    // PATH is split with PATH_SEPARATOR, not `:`: Windows uses `;` and drive letters already contain a colon.
    public function test_path_is_split_with_the_os_separator(): void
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

            $this->assertSame($berkas, BinaryFinder::onPath($cari));
        } finally {
            @unlink($berkas ?? '');
            putenv('PATH='.$asli);
        }
    }
}
