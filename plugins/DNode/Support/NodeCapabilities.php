<?php

namespace App\Plugins\DNode\Support;

use App\Support\PluginLifecycle;
use App\Support\Runner;

/**
 * Apa yang mesin INI sanggup lakukan terhadap paket yang dikirimkan kepadanya.
 * Dilaporkan ke calon pengelola saat adopsi supaya sisi pengirim bisa menolak
 * kiriman yang pasti gagal di sini — bukan menawarkannya lalu gagal di ujung.
 */
final class NodeCapabilities
{
    /** @return array{kernel_version: string, frontend_build: bool, daemon_runner: bool, os: string} */
    public static function current(): array
    {
        return [
            'kernel_version' => (string) config('workspace.kernel_version'),
            'frontend_build' => self::hasExecutable('npm'),
            'daemon_runner' => self::daemonRunnerAvailable(),
            'os' => PHP_OS_FAMILY,
        ];
    }

    /**
     * Daemon paket cuma benar-benar menyala kalau ada yang menjalankannya: drunnerd,
     * atau launchd lewat plist. Di image Docker tak ada keduanya — daemon di sana
     * dijalankan Supervisor dari konfigurasi yang ikut image, dan `daemon:sync` tak
     * punya jalan masuk ke situ.
     */
    private static function daemonRunnerAvailable(): bool
    {
        return Runner::terpasang() || self::hasExecutable('launchctl');
    }

    /**
     * Cari `$binary` di PATH yang sama dengan yang dipakai `PluginLifecycle::rebuild()`.
     *
     * Ditelusuri sendiri, BUKAN lewat `command -v`: `command` adalah builtin shell, dan
     * `Process::run([...])` berjalan tanpa shell — macOS kebetulan punya `/usr/bin/command`
     * sebagai executable sungguhan sehingga lolos di sana, Debian tidak punya sama sekali
     * sehingga jawabannya SELALU `false` di Linux. Node core (Debian) karena itu
     * mengiklankan dirinya tak bisa membangun frontend padahal npm ada di dalamnya.
     *
     * PATH-nya sendiri wajib milik `PluginLifecycle`, bukan PATH proses: worker
     * Octane/queue di macOS lahir dari launchd, yang PATH-nya tak memuat nvm.
     */
    private static function hasExecutable(string $binary): bool
    {
        // Nama yang mengandung pemisah path bukan "binary di PATH" — menolaknya di sini
        // menutup pencarian di luar direktori PATH.
        if ($binary === '' || str_contains($binary, '/')) {
            return false;
        }

        foreach (explode(PATH_SEPARATOR, app(PluginLifecycle::class)->buildPath()) as $dir) {
            if ($dir !== '' && @is_executable(rtrim($dir, '/').'/'.$binary)) {
                return true;
            }
        }

        return false;
    }
}
