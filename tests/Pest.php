<?php

use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Process;
use Tests\TestCase;

/*
|--------------------------------------------------------------------------
| Test Case
|--------------------------------------------------------------------------
|
| The closure you provide to your test functions is always bound to a specific PHPUnit test
| case class. By default, that class is "PHPUnit\Framework\TestCase". Of course, you may
| need to change it using the "pest()" function to bind a different classes or traits.
|
*/

// Paket memegang testnya sendiri (plugins/{Nama}/Tests/), jadi ikatan TestCase harus
// menyebut direktori itu juga — tanpa ini test Pest gaya-fungsi di dalam paket lahir
// tanpa aplikasi Laravel, dan gagalnya berbunyi "Target class [config] does not exist".
$featurePaket = array_merge(
    glob(__DIR__.'/../plugins/*/Tests/Feature') ?: [],
    glob(__DIR__.'/../widgets/*/Tests/Feature') ?: [],
);

pest()->extend(TestCase::class)
    ->use(RefreshDatabase::class)
    ->in('Feature', ...$featurePaket);

/*
|--------------------------------------------------------------------------
| Expectations
|--------------------------------------------------------------------------
|
| When you're writing tests, you often need to check that values meet certain conditions. The
| "expect()" function gives you access to a set of "expectations" methods that you can use
| to assert different things. Of course, you may extend the Expectation API at any time.
|
*/

expect()->extend('toBeOne', function () {
    return $this->toBe(1);
});

/*
|--------------------------------------------------------------------------
| Functions
|--------------------------------------------------------------------------
|
| While Pest is very powerful out-of-the-box, you may have some testing code specific to your
| project that you don't want to repeat in every file. Here you can also expose helpers as
| global functions to help you to reduce the number of lines of code in your test files.
|
*/

function something()
{
    // ..
}

/**
 * Hapus folder beserta isinya, tanpa memanggil shell.
 *
 * Test dulu memakai `exec('rm -rf ...')` untuk ini. Windows tidak punya `rm`, jadi
 * di sana perintahnya gagal diam-diam ("'rm' is not recognized...") dan folder uji
 * menumpuk sampai test berikutnya ikut terganggu.
 */
function hapusFolderTes(string $dir): void
{
    if (! is_dir($dir)) {
        return;
    }

    $isi = new RecursiveIteratorIterator(
        new RecursiveDirectoryIterator($dir, FilesystemIterator::SKIP_DOTS),
        RecursiveIteratorIterator::CHILD_FIRST
    );

    foreach ($isi as $item) {
        // is_link() dicek duluan: symlink ke folder lolos isDir() dan menghapusnya
        // lewat rmdir() akan menembus ke folder tujuan, bukan memutus tautannya.
        if (is_link($item->getPathname())) {
            @unlink($item->getPathname());
        } elseif ($item->isDir()) {
            @rmdir($item->getPathname());
        } else {
            @unlink($item->getPathname());
        }
    }

    @rmdir($dir);
}

/** Home user, termasuk di Windows yang tidak punya HOME. Padanan test dari DWebEnvPath::home(). */
function homeTes(): string
{
    return $_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: sys_get_temp_dir());
}

/**
 * Jalankan perintah di dalam sebuah folder, tanpa menuliskan `cd` di string perintah.
 *
 * Test dulu memakai `exec("cd {$dir} && git ...")`. Di cmd.exe, `cd` tanpa `/d` TIDAK pindah
 * drive: folder fixture di C:\Temp tak pernah jadi cwd kalau repo ada di drive D:, jadi
 * perintah git-nya jalan di repo server ini sendiri — sempat melahirkan commit liar di repo
 * core. Process::path() memasang cwd lewat API proses, bukan lewat shell, jadi benar di semua
 * OS.
 *
 * Mengembalikan output penuh (stdout digabung stderr), seperti shell_exec.
 */
function jalankanDiFolder(string $dir, string $perintah): string
{
    $hasil = Process::path($dir)->run($perintah);

    return $hasil->output().$hasil->errorOutput();
}

/** Padanan exec(): baris terakhir yang tidak kosong, sudah di-trim. Lihat jalankanDiFolder(). */
function barisAkhirDiFolder(string $dir, string $perintah): string
{
    $baris = array_filter(
        array_map('rtrim', preg_split('/\R/', jalankanDiFolder($dir, $perintah)) ?: []),
        fn (string $b) => trim($b) !== ''
    );

    return $baris === [] ? '' : trim((string) end($baris));
}
