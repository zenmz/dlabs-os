<?php

namespace App\Support;

/**
 * Answers "is this tool on PATH, and where?" in PHP, not via the shell.
 * `command -v` fails on Windows (cmd.exe) and reads as "tool missing"; unlike AiConfigService::binaryPath() this checks PATH only, which is right for build tools.
 */
class BinaryFinder
{
    /** Full path of a tool on PATH, or null; on Windows CLIs land as `.exe` or npm `.cmd`/`.bat` shims. */
    public static function diPath(string $nama): ?string
    {
        foreach (self::direktoriPath() as $dir) {
            foreach (self::kandidatNama($nama) as $berkas) {
                $path = $dir.DIRECTORY_SEPARATOR.$berkas;

                if (self::bisaDijalankan($path)) {
                    return $path;
                }
            }
        }

        return null;
    }

    public static function ada(string $nama): bool
    {
        return self::diPath($nama) !== null;
    }

    /** @return list<string> */
    private static function direktoriPath(): array
    {
        $dirs = [];

        foreach (explode(PATH_SEPARATOR, (string) (getenv('PATH') ?: '')) as $dir) {
            $dir = rtrim(trim($dir), '/\\');

            if ($dir !== '') {
                $dirs[] = $dir;
            }
        }

        return $dirs;
    }

    /** @return list<string> */
    private static function kandidatNama(string $nama): array
    {
        return PHP_OS_FAMILY === 'Windows'
            ? [$nama.'.exe', $nama.'.cmd', $nama.'.bat', $nama]
            : [$nama];
    }

    /** Windows has no POSIX permission bits, so mere file existence decides there. */
    private static function bisaDijalankan(string $path): bool
    {
        return PHP_OS_FAMILY === 'Windows' ? is_file($path) : is_executable($path);
    }
}
