<?php

namespace App\Support\Updater;

use App\Models\Setting;
use App\Support\PackageRepoGuard;
use Illuminate\Support\Facades\Process;

/**
 * Pembaruan node lewat git: fetch, lalu fast-forward yang memang bisa di-fast-forward.
 *
 * Statusnya R&D, jadi yang terdeteksi langsung diterapkan — tapi tak pernah dipaksakan.
 * Repo yang menyimpan kerja belum tersalin dan repo yang riwayatnya menyimpang DILEWATI
 * dan dilaporkan; menariknya berarti mesin yang menghapus pekerjaan pemiliknya sendiri
 * dari sebuah cron.
 */
class Updater
{
    public const SETTING_KEY = 'updater_last_run';

    /** Berapa `git fetch` boleh jalan berbarengan — lihat `fetchAll()`. */
    private const FETCH_SERENTAK = 6;

    public const STATE_CURRENT = 'current';

    public const STATE_BEHIND = 'behind';

    public const STATE_UPDATED = 'updated';

    public const STATE_SKIPPED = 'skipped';

    public function __construct(private readonly RepoInventory $inventory) {}

    /**
     * Periksa tanpa mengubah apa pun.
     *
     * `$fetch = false` menjawab dari ref remote yang SUDAH ada di disk — tanpa jaringan,
     * jadi jawabannya seketika tapi setua `fetch` terakhir. Itu yang dipakai layar saat
     * dibuka; memaksanya menunggu jaringan berarti satu permintaan HTTP menahan worker
     * lebih dari semenit di instalasi dengan dua puluhan repo.
     *
     * `state` memakai kosakata mesin (`current`/`behind`/`skipped`/`updated`) — kalimat
     * untuk layar dirakit pemakainya lewat i18n, bukan dikirim jadi dari sini.
     *
     * @return array<int, array{name: string, path: string, state: string, behind: int, reason: ?string, incoming: string[], fetched: bool}>
     */
    public function check(?string $only = null, bool $fetch = true): array
    {
        $repos = $this->inventory->all();

        if ($only !== null) {
            $repos = array_intersect_key($repos, [$only => null]);
        }

        $gagalFetch = $fetch ? $this->fetchAll($repos) : [];
        $report = [];

        foreach ($repos as $name => $path) {
            $report[] = $this->inspect($name, new GitRepo($path), $fetch && ! in_array($name, $gagalFetch, true), $fetch);
        }

        return $report;
    }

    /**
     * Keadaan SATU repo. Dipakai layar, yang meminta tiap barisnya sendiri-sendiri supaya
     * daftarnya bisa tampil sebelum satu pun jawaban datang.
     *
     * @return array<string, mixed>|null null = nama repo itu tak ada di instalasi ini
     */
    public function checkOne(string $name, bool $fetch = true): ?array
    {
        $path = $this->inventory->all()[$name] ?? null;

        if ($path === null) {
            return null;
        }

        $repo = new GitRepo($path);
        $fetched = $fetch ? $repo->fetch() : false;

        return $this->inspect($name, $repo, $fetched, $fetch);
    }

    /**
     * Daftar repo tanpa menyentuh git sama sekali — yang dipakai layar untuk menggambar
     * barisnya lebih dulu.
     *
     * @return array<int, array{name: string, path: string}>
     */
    public function repos(): array
    {
        return array_map(
            fn (string $name, string $path) => ['name' => $name, 'path' => $path],
            array_keys($this->inventory->all()),
            array_values($this->inventory->all()),
        );
    }

    /**
     * Fetch seluruh repo BERSAMAAN. Berurutan, dua puluhan repo di atas SSH memakan lebih
     * dari semenit — cukup lama untuk membuat jalur UI-nya tak bisa dipakai sama sekali.
     *
     * @param  array<string, string>  $repos
     * @return string[] nama repo yang fetch-nya gagal
     */
    private function fetchAll(array $repos): array
    {
        $gagal = [];

        // Berombak enam-enam, bukan dua puluhan sekaligus: server git menolak sebagian
        // koneksi SSH yang datang berbarengan, dan yang tertolak terbaca sebagai remote
        // yang mati. Berurutan penuh memakan lebih dari semenit, jadi bukan itu jalannya.
        foreach (array_chunk($repos, self::FETCH_SERENTAK, preserve_keys: true) as $gelombang) {
            $hasil = Process::concurrently(function ($pool) use ($gelombang) {
                foreach ($gelombang as $path) {
                    $pool->path($path)->timeout(60)->command(['git', 'fetch', '--prune']);
                }
            });

            foreach (array_keys($gelombang) as $i => $name) {
                if (! $hasil[$i]->successful()) {
                    $gagal[] = $name;
                }
            }
        }

        return $gagal;
    }

    /**
     * Terapkan yang bisa diterapkan.
     *
     * Repo core ditarik PALING AKHIR, dan itu bukan soal urutan yang rapi: proses ini
     * sendiri berjalan dari kode core, dan PHP memuat kelas secara malas — kelas yang
     * baru diautoload sesudah merge akan datang dari pohon yang sudah berubah di
     * tengah jalan.
     *
     * @return array{repos: array<int, array<string, mixed>>, changed: string[], rebuild: ?array}
     */
    public function apply(?string $only = null, bool $dryRun = false, bool $rebuild = true): array
    {
        $repos = [];
        $changed = [];

        foreach ($this->urutkanCoreTerakhir($this->check($only)) as $status) {
            if ($status['state'] !== self::STATE_BEHIND || $dryRun) {
                $repos[] = $status;

                continue;
            }

            $repo = new GitRepo($status['path']);

            if ($repo->fastForward()) {
                $status['state'] = self::STATE_UPDATED;
                $changed[] = $status['name'];
            } else {
                $status['state'] = self::STATE_SKIPPED;
                $status['reason'] = 'git merge --ff-only gagal';
            }

            $repos[] = $status;
        }

        $hasil = [
            'repos' => $repos,
            'changed' => $changed,
            'rebuild' => $changed !== [] && $rebuild && ! $dryRun ? $this->rebuild() : null,
        ];

        if (! $dryRun) {
            Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => [
                'at' => now()->toIso8601String(),
                ...$hasil,
            ]]);
        }

        return $hasil;
    }

    /** Hasil jalan terakhir, untuk ditampilkan tanpa menjalankan apa pun lagi. */
    public function lastRun(): ?array
    {
        $value = Setting::query()->where('key', self::SETTING_KEY)->value('value');

        return is_array($value) ? $value : null;
    }

    /**
     * Rebuild dijalankan sebagai PROSES BARU, bukan `PluginLifecycle::rebuild()` di sini:
     * pohon kode yang barusan bergerak tak boleh dilanjutkan oleh proses yang memuatnya
     * sebelum bergerak.
     *
     * @return array{ok: bool, output: string}
     */
    private function rebuild(): array
    {
        $result = Process::path(base_path())
            ->timeout((int) config('dsystem.rebuild_timeout', 600))
            ->run('php artisan update:rebuild');

        return [
            'ok' => $result->successful(),
            'output' => trim($result->errorOutput() ?: $result->output()),
        ];
    }

    /** @return array{name: string, path: string, state: string, behind: int, reason: ?string, incoming: string[], fetched: bool} */
    private function inspect(string $name, GitRepo $repo, bool $fetched, bool $fetchDicoba): array
    {
        $status = [
            'name' => $name,
            'path' => $repo->path,
            'state' => self::STATE_CURRENT,
            'behind' => 0,
            'reason' => null,
            'incoming' => [],
            'fetched' => $fetched,
        ];

        $lewati = fn (string $reason) => [...$status, 'state' => self::STATE_SKIPPED, 'reason' => $reason];

        if ($fetchDicoba && ! $fetched) {
            return $lewati('repo tak bisa dihubungi (git fetch gagal)');
        }

        if ($repo->branch() === null) {
            return $lewati('HEAD tak menempel di cabang mana pun');
        }

        if ($repo->upstream() === null) {
            return $lewati('cabang ini tak melacak remote mana pun');
        }

        $behind = $repo->behind();

        if ($behind === 0) {
            return $status;
        }

        // Penjaga yang sama dengan `plugin:uninstall`: yang dilindungi bukan keberadaan
        // `.git`, melainkan kerja yang belum tersalin ke mana pun.
        if ($pending = PackageRepoGuard::pendingWork($repo->path)) {
            return $lewati($pending);
        }

        if (! $repo->fastForwardable()) {
            return $lewati('riwayatnya menyimpang — tak bisa fast-forward');
        }

        return [...$status, 'state' => self::STATE_BEHIND, 'behind' => $behind, 'incoming' => $repo->incoming()];
    }

    /** @param array<int, array<string, mixed>> $repos */
    private function urutkanCoreTerakhir(array $repos): array
    {
        usort($repos, fn ($a, $b) => ($a['name'] === 'core' ? 1 : 0) <=> ($b['name'] === 'core' ? 1 : 0));

        return $repos;
    }
}
