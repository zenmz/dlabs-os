<?php

namespace App\Support;

use Illuminate\Support\Facades\Process;

/**
 * Folder paket di mesin pengembang adalah clone dari repo paketnya sendiri, jadi
 * `plugin:uninstall` yang menghapus direktori bisa menghapus commit yang belum
 * pernah sampai ke mana-mana. Yang dijaga bukan keberadaan `.git`, melainkan kerja
 * yang belum tersalin: perubahan belum di-commit, atau commit belum di-push.
 */
class PackageRepoGuard
{
    /** Alasan menahan penghapusan, atau null kalau tak ada yang bisa hilang. */
    public static function pendingWork(string $packageDir): ?string
    {
        // Submodule menaruh gitdir-nya di `.git/modules/` dan menyisakan `.git` berupa
        // BERKAS penunjuk, bukan direktori — `is_dir()` di sini membuat guard diam-diam
        // berhenti melindungi tepat paket yang paling mungkin punya kerja belum ter-push.
        if (! file_exists($packageDir.'/.git')) {
            return null;
        }

        $belumCommit = self::gitOutput($packageDir, ['status', '--porcelain']);

        if ($belumCommit === null) {
            return 'isinya tak bisa diperiksa git';
        }

        if ($belumCommit !== '') {
            return 'ada perubahan yang belum di-commit';
        }

        $belumPush = self::gitOutput($packageDir, ['log', '--branches', '--not', '--remotes', '--oneline']);

        return match (true) {
            $belumPush === null => 'isinya tak bisa diperiksa git',
            $belumPush !== '' => 'ada commit yang belum di-push',
            default => null,
        };
    }

    public static function reason(string $slug, string $packageDir, string $pending): string
    {
        return "Folder paket \"{$slug}\" adalah repo git dan {$pending} — menghapusnya berarti "
            ."kehilangan kerja itu tanpa jalan pulang.\n"
            ."  Periksa dengan `git -C {$packageDir} status`, push, lalu ulangi.\n"
            .'  Kalau memang mau dibuang: tambahkan --discard-repo.';
    }

    /** Keluaran git yang sudah di-trim, atau null kalau perintahnya gagal. */
    private static function gitOutput(string $dir, array $args): ?string
    {
        $result = Process::path($dir)->run(array_merge(['git'], $args));

        return $result->successful() ? trim($result->output()) : null;
    }
}
