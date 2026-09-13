<?php

namespace App\Support\Daemon;

/**
 * Jembatan antara satu daemon (slug + rencana eksekusi) dan service-manager OS
 * tempat DLabsOS berjalan. `App\Support\DaemonManager` tetap satu-satunya
 * pemilik discover()/build()/sync() — kelas ini hanya menjalankan bagian yang
 * berbeda per OS: mendaftarkan, menyalakan, dan melepas satu proses persisten.
 *
 * Kontrak "path" longgar sengaja: plist (macOS), unit file (systemd), atau
 * task name (Windows Task Scheduler) — pemanggil hanya butuh tahu apakah
 * sesuatu berubah, bukan bentuk konkretnya.
 */
interface ServiceManager
{
    /**
     * Lokasi descriptor service untuk satu slug (plist/unit file/nama task).
     * Dipakai untuk pengecekan "apakah sudah ada" tanpa harus install dulu.
     */
    public function unitPath(string $slug): string;

    /**
     * Render (dan, kalau $tulis, tulis) descriptor service dari rencana
     * eksekusi ({program, cwd, env} — lihat DaemonManager::rencana()).
     *
     * @param  array{program: list<string>, cwd: string, env: array<string, string>}  $rencana
     * @return array{path: string, changed: bool}
     */
    public function install(string $slug, array $rencana, bool $tulis = true): array;

    /**
     * Muat/segarkan service (idempoten). Restart hanya kalau $changed —
     * dipanggil blanket oleh sync() tiap plugin/widget install/uninstall,
     * jadi daemon lain yang tak berubah tak boleh ikut restart.
     */
    public function bootstrap(string $slug, bool $changed = false): void;

    /** Lepas service dari service-manager + hapus descriptor-nya. */
    public function remove(string $slug): void;

    public function isLoaded(string $slug): bool;

    /** Slug yang punya descriptor ter-generate oleh manager ini. */
    public function installedSlugs(): array;
}
