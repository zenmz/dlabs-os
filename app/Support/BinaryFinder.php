<?php

namespace App\Support;

/**
 * "Apakah perkakas ini ada di PATH, dan di mana?" — dijawab di PHP, bukan lewat shell.
 *
 * `command -v` hanya ada di shell POSIX. Di Windows, `Process::run()` berjalan lewat
 * `cmd.exe`, jadi tiap pemanggilan `sh -c 'command -v …'` GAGAL di sana — dan gagalnya
 * terbaca sebagai "perkakasnya tak ada", bukan sebagai "caranya salah". Itu kelas cacat
 * yang menuntun ke kesimpulan yang keliru: perakitan melaporkan engine tak ditemukan di
 * mesin yang sebenarnya punya.
 *
 * Beda dari `AiConfigService::binaryPath()`, yang menjawab pertanyaan lain: di sana yang
 * dicari satu produk di lokasi pemasangan yang lazim (`~/.local/bin`, `%APPDATA%/npm`, …)
 * walau ia tak ada di PATH. Di sini cuma PATH — dan itu memang pertanyaan yang benar untuk
 * perkakas build.
 */
class BinaryFinder
{
    /**
     * Path lengkap perkakas di PATH, atau null.
     *
     * Di Windows nama telanjang hampir tak pernah cocok: CLI mendarat sebagai `.exe`,
     * atau sebagai shim `.cmd`/`.bat` kalau dipasang lewat npm.
     */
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

    /**
     * Windows tak punya bit izin POSIX: `is_executable()` di sana menilai dari PATHEXT, dan
     * `.cmd`/`.bat` bisa lolos atau tidak tergantung isi variabel itu. Yang menentukan di
     * sana cuma "berkasnya ada".
     */
    private static function bisaDijalankan(string $path): bool
    {
        return PHP_OS_FAMILY === 'Windows' ? is_file($path) : is_executable($path);
    }
}
