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

function deleteTestDirectory(string $dir): void
{
    if (! is_dir($dir)) {
        return;
    }

    $entries = new RecursiveIteratorIterator(
        new RecursiveDirectoryIterator($dir, FilesystemIterator::SKIP_DOTS),
        RecursiveIteratorIterator::CHILD_FIRST
    );

    foreach ($entries as $item) {
        // rmdir() on a symlink to a directory would delete the target's contents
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

function testHome(): string
{
    return $_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: sys_get_temp_dir());
}

// Process::path() sets cwd via the process API; `cd` in cmd.exe does not switch drives
function runInDirectory(string $dir, string $command): string
{
    $result = Process::path($dir)->run($command);

    return $result->output().$result->errorOutput();
}

function lastLineInDirectory(string $dir, string $command): string
{
    $lines = array_filter(
        array_map('rtrim', preg_split('/\R/', runInDirectory($dir, $command)) ?: []),
        fn (string $line) => trim($line) !== ''
    );

    return $lines === [] ? '' : trim((string) end($lines));
}

// Old names kept because custom package repos (DCode, DSpec, DVault) still call them.
function hapusFolderTes(string $dir): void
{
    deleteTestDirectory($dir);
}

function homeTes(): string
{
    return testHome();
}

function jalankanDiFolder(string $dir, string $command): string
{
    return runInDirectory($dir, $command);
}

function barisAkhirDiFolder(string $dir, string $command): string
{
    return lastLineInDirectory($dir, $command);
}
