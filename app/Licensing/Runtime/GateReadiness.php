<?php

namespace App\Licensing\Runtime;

use App\Contracts\InstalledSurfaces;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Support\Carbon;

/**
 * Kesiapan gerbang core — mode OBSERVASI, bukan penegakan.
 *
 * `licensing.core_gate` sengaja mati: menyalakannya salah sedikit berarti
 * pemiliknya sendiri tak bisa masuk ke desktopnya, jadi syaratnya bukti dari
 * instalasi nyata, bukan test hijau. Sampai sesi ini tak ada yang mengumpulkan
 * bukti itu, sehingga "menunggu beberapa hari" berarti menunggu pasif dan dua
 * hal baru ketahuan SESUDAH diarmir:
 *
 *   1. apakah masa coba stabil lintas hari (tak ada jejak historisnya), dan
 *   2. seberapa luas dampaknya — daftar permukaan pemulihan tak memuat satu
 *      pun widget, jadi seluruh rail berubah jadi LicenseGate begitu menyala.
 *
 * Kelas ini menjawab keduanya tanpa menggerbang apa pun.
 */
final class GateReadiness
{
    public const string CORE_PRODUCT_ID = 'dlabsos-core';

    public function __construct(
        private readonly LicenseService $license,
        private readonly TrialService $trials,
        private readonly LicenseFreshness $freshness,
        // Kontrak core, BUKAN PluginManager: mesin lisensi tak boleh menyeret
        // kode plugin (dijaga LicenseLifecycleTest di level kode sumber).
        private readonly InstalledSurfaces $surfaces,
    ) {}

    /**
     * Permukaan yang AKAN tertutup kalau gerbang dinyalakan hari ini —
     * seluruh plugin & widget terpasang dikurangi `licensing.recovery_surfaces`.
     *
     * Plugin dan widget dipisah karena bedanya bermakna: plugin yang tertutup
     * menyisakan window yang bisa dibuka lagi nanti, widget yang tertutup
     * mengubah rail jadi deretan gerbang yang menatap balik sepanjang waktu.
     *
     * @return array{plugins: string[], widgets: string[], slugs: string[], count: int}
     */
    public function simulate(): array
    {
        $recovery = (array) config('licensing.recovery_surfaces', []);

        $plugins = array_values(array_diff($this->surfaces->pluginSlugs(), $recovery));
        $widgets = array_values(array_diff($this->surfaces->widgetSlugs(), $recovery));
        sort($plugins);
        sort($widgets);

        return [
            'plugins' => $plugins,
            'widgets' => $widgets,
            'slugs' => [...$plugins, ...$widgets],
            'count' => count($plugins) + count($widgets),
        ];
    }

    /**
     * Rekam keadaan hari ini — idempoten: dipanggil sepuluh kali dalam sehari
     * tetap satu baris. Yang direkam keadaan APA ADANYA (`status()`, yang tak
     * pernah memulai trial): observasi tak boleh mengubah apa yang diamatinya,
     * dan memulai masa coba core sekarang justru membakarnya sebelum ada satu
     * pun user yang digerbang.
     */
    public function snapshotToday(): GateSnapshot
    {
        // "Hari" di sini mengikuti `app.timezone` (UTC), sama seperti seluruh
        // timestamp lain di app ini — jadi di mesin WIB pergantian harinya jam
        // 07:00 pagi. Disebut supaya tanggal yang terlihat "kemarin" tak dikira
        // cacat; memberi fitur ini timezone sendiri justru membuatnya satu-satunya
        // yang berbeda.
        $today = Carbon::now()->toDateString();

        // whereDate, bukan where: kolomnya di-cast `date` sehingga nilai
        // tersimpan punya komponen jam — perbandingan string mentah akan
        // meleset dan melahirkan baris kedua di hari yang sama.
        $existing = GateSnapshot::query()->whereDate('observed_on', $today)->first();
        if ($existing !== null) {
            return $existing;
        }

        $core = $this->license->status(self::CORE_PRODUCT_ID);
        $trials = $this->runningTrials();
        $freshness = $this->freshness->summary();
        $simulation = $this->simulate();

        return GateSnapshot::query()->create([
            'observed_on' => $today,
            'core_status' => $core->status,
            'core_allowed' => $core->allowed,
            'trials' => $trials,
            'clock_suspicious' => collect($trials)->contains(fn (array $t) => $t['clock_suspicious'] ?? false),
            'stale' => (bool) ($freshness['stale'] ?? false),
            'forked' => (bool) ($freshness['forked'] ?? false),
            'would_block_count' => $simulation['count'],
            'would_block_slugs' => $simulation['slugs'],
        ]);
    }

    /**
     * Ringkasan untuk License Center: keadaan hari ini + berapa hari BERTURUT
     * tercatat sehat sampai hari ini. Rangkaian yang putus dihitung ulang dari
     * nol — itulah gunanya: satu hari buruk tak boleh tenggelam di rata-rata.
     */
    public function summary(): array
    {
        $today = $this->snapshotToday();

        return [
            'armed' => (bool) config('licensing.core_gate', false),
            'core_status' => $today->core_status,
            'core_allowed' => $today->core_allowed,
            'trials' => $today->trials,
            'clock_suspicious' => $today->clock_suspicious,
            'stale' => $today->stale,
            'forked' => $today->forked,
            'healthy_streak_days' => $this->healthyStreakDays(),
            'observed_days' => GateSnapshot::query()->count(),
            'would_block' => $this->simulate(),
        ];
    }

    /** @return int hari sehat berturut-turut yang berakhir di snapshot terbaru */
    private function healthyStreakDays(): int
    {
        $streak = 0;

        foreach (GateSnapshot::query()->orderByDesc('observed_on')->get() as $snapshot) {
            if (! $snapshot->isHealthy()) {
                break;
            }
            $streak++;
        }

        return $streak;
    }

    /**
     * Masa coba yang benar-benar berjalan, apa pun produknya.
     *
     * Bukan hanya core: selama gerbang mati, `require('dlabsos-core')` tak
     * pernah dipanggil sehingga trial core belum pernah lahir. Yang bisa
     * membuktikan MEKANISMEnya bekerja lintas hari adalah trial yang memang
     * hidup di instalasi ini (mis. `dlabsos-dkit`) — jalur kodenya sama persis.
     *
     * @return array<int, array<string, mixed>>
     */
    private function runningTrials(): array
    {
        return TrialRecord::query()->orderBy('product_id')->get()
            ->map(fn (TrialRecord $t) => [
                'product_id' => $t->product_id,
                ...$this->trials->evaluate($t->product_id)->toArray(),
            ])
            ->all();
    }
}
