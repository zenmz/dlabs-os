<?php

namespace Tests\Feature;

use Symfony\Component\Finder\Finder;
use Tests\TestCase;

/** Guards POSIX-only shell patterns in core (`rm -rf`, `cd` without /d, `command -v`, ':'-joined PATH); package tests live in their own repos. */
class CrossOsConventionTest extends TestCase
{
    public function test_core_tests_do_not_call_posix_commands_through_shell(): void
    {
        $violations = [];

        foreach ($this->files(base_path('tests'), '*.php') as $file) {
            // Pest.php documents these patterns in its helpers
            if ($file->getFilename() === 'Pest.php') {
                continue;
            }

            foreach ($this->lines($file->getRealPath()) as $n => $line) {
                if ($this->isComment($line)) {
                    continue;
                }

                if (preg_match('/\b(exec|shell_exec|passthru|system)\s*\(\s*[\'"](rm -rf|cd )/', $line)
                    || preg_match('/\b(exec|shell_exec|passthru|system)\s*\(\s*[\'"]cd [\'"]/', $line)) {
                    $violations[] = $file->getRelativePathname().':'.($n + 1).'  '.trim($line);
                }
            }
        }

        $this->assertSame([], $violations, "POSIX shell pattern in core tests — use deleteTestDirectory()/runInDirectory() from tests/Pest.php:\n".implode("\n", $violations));
    }

    public function test_core_does_not_look_up_binaries_with_command_v(): void
    {
        $violations = [];

        foreach ($this->files(base_path('app'), '*.php') as $file) {
            foreach ($this->lines($file->getRealPath()) as $n => $line) {
                if ($this->isComment($line)) {
                    continue;
                }

                if (str_contains($line, 'command -v')) {
                    $violations[] = $file->getRelativePathname().':'.($n + 1).'  '.trim($line);
                }
            }
        }

        $this->assertSame([], $violations, "`command -v` exists only in POSIX shells — use App\\Support\\BinaryFinder:\n".implode("\n", $violations));
    }

    public function test_core_does_not_join_path_with_colon(): void
    {
        $violations = [];

        foreach ($this->files(base_path('app'), '*.php') as $file) {
            foreach ($this->lines($file->getRealPath()) as $n => $line) {
                if ($this->isComment($line)) {
                    continue;
                }

                if (preg_match('/implode\s*\(\s*[\'"]:\s*[\'"]\s*,/', $line)) {
                    $violations[] = $file->getRelativePathname().':'.($n + 1).'  '.trim($line);
                }
            }
        }

        $this->assertSame([], $violations, "PATH must be joined with PATH_SEPARATOR, not ':' (breaks Windows drive letters like C:\\):\n".implode("\n", $violations));
    }

    // Comment lines are skipped: explaining a banned pattern necessarily names it
    private function isComment(string $line): bool
    {
        $trimmed = ltrim($line);

        return $trimmed === ''
            || str_starts_with($trimmed, '//')
            || str_starts_with($trimmed, '*')
            || str_starts_with($trimmed, '/*')
            || str_starts_with($trimmed, '#');
    }

    private function files(string $dir, string $pattern): Finder
    {
        return (new Finder)->files()->in($dir)->name($pattern);
    }

    /** @return list<string> */
    private function lines(string $path): array
    {
        return preg_split('/\R/', (string) file_get_contents($path)) ?: [];
    }
}
