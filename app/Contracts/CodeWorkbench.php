<?php

namespace App\Contracts;

/**
 * Kontrak core untuk menyerahkan repo dan pekerjaan ke perkakas kode yang
 * terpasang, tanpa penyerahnya perlu tahu siapa yang menerimanya.
 *
 * Ada karena arahnya tak boleh langsung: DProject tak boleh `use
 * App\Plugins\DCode\*` (dan sebaliknya) — keduanya paket yang harus bisa dicopot
 * sendiri-sendiri, dan `dcode_tasks.project_id` terikat tabel `projects` inti yang
 * aturannya hanya perkakas itu yang tahu. Pola sejajar {@see ProjectDomainResolver}:
 * kontrak di inti, implementasi di paket, resolusi lewat container.
 *
 * Tak ada implementasi default: pemanggil WAJIB memeriksa `App::bound()` lebih
 * dulu. Implementasi kosong yang diam-diam menelan kiriman akan membuat tombolnya
 * tampak bekerja padahal tak ada yang menerima.
 */
interface CodeWorkbench
{
    /**
     * Siapkan repo `$repoPath` supaya bisa dibuka, dan kembalikan id `projects` inti
     * yang mewakilinya — itulah yang dioper ke window perkakas sebagai `projectId`.
     */
    public function openRepo(string $repoPath): int;

    /**
     * @param  string  $externalRef  identitas pekerjaan ini di sistem asalnya (mis. uid task),
     *                               dipakai untuk menolak kiriman kedua atas pekerjaan yang sama
     * @return array{id: int, created: bool}
     */
    public function pushTask(string $repoPath, string $title, ?string $description, string $externalRef): array;
}
