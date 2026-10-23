<?php

namespace App\Contracts;

/**
 * Kontrak core untuk mencatatkan pekerjaan ke pelacak proyek yang terpasang, tanpa
 * pemanggilnya perlu tahu siapa yang melacaknya.
 *
 * Pemanggilnya paket lain: perkakas kode menyusulkan keadaan task (`upsertTask`),
 * perencana menanam rencana yang sudah dikonfirmasi (`plantWork`) dan membaca statusnya
 * balik (`workFor`). Arah sebaliknya, pelacak menyerahkan pekerjaan ke perkakas kode,
 * lewat {@see CodeWorkbench}. Tak ada yang meng-`use` paket pelacak (ADR-033, ADR-057).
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

    /**
     * Tanam rencana yang SUDAH dikonfirmasi orang ke project milik `$repoPath`: satu transaksi,
     * tak pernah parsial, idempoten per `$originRef#key`; pekerjaan baru selalu berstatus awal.
     * `parent` = key baris sebelumnya, ref wadah project itu, atau null (akar, hanya `module`).
     * Baris yang pernah ditanam lalu dihapus di pelacak, beserta turunannya, tidak dibuat ulang
     * dan masuk `removed_keys`; `refs` hanya memuat baris yang ada.
     *
     * @param  list<array{key: string, type: 'module'|'task', name: string, description?: string|null, parent?: string|null}>  $rows
     * @return array{created: bool, created_keys: list<string>, removed_keys: list<string>, refs: array<string, string>}|null null = repo tak dilacak
     *
     * @throws PlanRejected penolakan permanen; mengulang dengan masukan sama tak akan berhasil
     * @throws \Throwable selain itu: gangguan sementara, boleh diulang
     */
    public function plantWork(string $repoPath, string $originRef, array $rows): ?array;

    /**
     * Baca balik, tak pernah menulis, urut sesuai `$refs`; ref di luar project milik `$repoPath` = `exists: false`.
     *
     * @param  list<string>  $refs
     * @return list<array{ref: string, name: string|null, status: 'todo'|'in_progress'|'review'|'blocked'|'done'|null, exists: bool}>|null null = repo tak dilacak
     *
     * @throws PlanRejected
     */
    public function workFor(string $repoPath, array $refs): ?array;
}
