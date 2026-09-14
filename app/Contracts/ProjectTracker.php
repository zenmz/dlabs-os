<?php

namespace App\Contracts;

/**
 * Kontrak core untuk mencatatkan pekerjaan perkakas kode ke pelacak proyek yang
 * terpasang, tanpa pencatatnya perlu tahu siapa yang melacaknya.
 *
 * Pasangan arah-balik {@see CodeWorkbench}: di sana pelacak menyerahkan pekerjaan ke
 * perkakas kode, di sini perkakas kode menyusulkan keadaannya kembali. Keduanya
 * terpisah karena arahnya tak boleh langsung — DCode tak boleh `use
 * App\Plugins\DProject\*` dan sebaliknya (ADR-033).
 *
 * Tak ada implementasi default: pemanggil WAJIB memeriksa `App::bound()` lebih dulu,
 * dan permukaan yang bergantung padanya tak digambar sama sekali saat tak ada yang
 * melacak — kontrol yang muncul tapi tak bisa dipakai adalah janji palsu.
 *
 * Sengaja TANPA `deleteTask`: menghapus pekerjaan di perkakas kode tak boleh
 * menghapus baris rencana di pelacak, sebab hapusnya menyeberang ke setiap node
 * yang ikut berbagi project itu.
 */
interface ProjectTracker
{
    /**
     * Project pelacak yang repo-nya `$repoPath`, atau null kalau repo ini tak
     * dilacak siapa pun.
     *
     * @return array{ref: string, name: string}|null
     */
    public function trackerFor(string $repoPath): ?array;

    /**
     * Wadah yang boleh menampung pekerjaan di project itu, urut tampil dan sudah
     * rata — hierarki dituliskan ke dalam `name`, bukan disusun ulang pemanggil.
     *
     * @return array<int, array{ref: string, name: string}>
     */
    public function containersFor(string $repoPath): array;

    /**
     * @param  string|null  $taskRef  null = belum pernah tercatat (buat baru, `$containerRef` wajib);
     *                                berisi = perbarui yang itu, `$containerRef` diabaikan
     * @param  array{title?: string, description?: string|null, status?: string|null}  $changes
     * @return array{ref: string, created: bool}|null null = pekerjaannya sudah tak ada di sana
     */
    public function upsertTask(string $repoPath, ?string $taskRef, ?string $containerRef, array $changes): ?array;

    /** Lepas tautan dari sisi pelacak; baris pelacaknya TETAP ada. */
    public function detachTask(string $taskRef): void;
}
