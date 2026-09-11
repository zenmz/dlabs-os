<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\GateSnapshot;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Carbon;
use Tests\TestCase;

/**
 * Mode OBSERVASI gerbang core — mengumpulkan bukti tanpa menggerbang apa pun.
 *
 * Yang dijaga di sini bukan cuma "kodenya jalan": (1) pengamatan tak boleh
 * mengubah yang diamati (tak memulai masa coba core, yang kalau terjadi berarti
 * membakar 30 hari sebelum ada satu pun user digerbang), dan (2) jejaknya harus
 * satu baris per hari — kalau tidak, "sudah berapa hari sehat" jadi angka yang
 * mengukur seberapa sering desktop dibuka, bukan seberapa lama keadaan stabil.
 */
class GateReadinessTest extends TestCase
{
    use RefreshDatabase;

    private const CORE = 'dlabsos-core';

    protected function tearDown(): void
    {
        Carbon::setTestNow();
        parent::tearDown();
    }

    private function gate(): GateReadiness
    {
        return $this->app->make(GateReadiness::class);
    }

    public function test_simulasi_mengecualikan_permukaan_pemulihan(): void
    {
        $recovery = (array) config('licensing.recovery_surfaces');
        $this->assertNotEmpty($recovery, 'daftar permukaan pemulihan kosong = pengarmiran menutup jalan keluarnya sendiri');

        $simulation = $this->gate()->simulate();

        foreach ($recovery as $slug) {
            $this->assertNotContains($slug, $simulation['slugs'], "permukaan pemulihan {$slug} tak boleh ikut tertutup");
        }
        $this->assertSame(count($simulation['plugins']) + count($simulation['widgets']), $simulation['count']);
    }

    /** Angka widget dipisah karena dampaknya beda: rail yang mati menatap balik sepanjang waktu. */
    public function test_simulasi_memisahkan_plugin_dan_widget_terpasang(): void
    {
        $simulation = $this->gate()->simulate();

        $this->assertNotEmpty($simulation['widgets'], 'tak ada widget terdeteksi — sumber daftarnya salah');
        $this->assertContains('dmarket-catalog', (array) config('licensing.recovery_surfaces'));
        $this->assertNotContains('dmarket-catalog', $simulation['plugins']);
    }

    public function test_snapshot_idempoten_dalam_satu_hari(): void
    {
        Carbon::setTestNow('2026-08-15 09:00:00');

        $pertama = $this->gate()->snapshotToday();
        Carbon::setTestNow('2026-08-15 23:00:00');
        $kedua = $this->gate()->snapshotToday();

        $this->assertSame($pertama->id, $kedua->id);
        $this->assertSame(1, GateSnapshot::query()->count());
    }

    public function test_hari_berikutnya_menghasilkan_baris_baru(): void
    {
        Carbon::setTestNow('2026-08-15 09:00:00');
        $this->gate()->snapshotToday();

        Carbon::setTestNow('2026-08-16 09:00:00');
        $this->gate()->snapshotToday();

        $this->assertSame(2, GateSnapshot::query()->count());
    }

    /** Observasi tak boleh mengubah yang diamati — masa coba core tak boleh lahir dari sini. */
    public function test_snapshot_tidak_memulai_masa_coba_core(): void
    {
        $this->gate()->snapshotToday();

        $this->assertSame('none', $this->app->make(TrialService::class)->evaluate(self::CORE)->state->value);
        $this->assertDatabaseMissing('license_trials', ['product_id' => self::CORE]);
    }

    /** Yang membuktikan mekanismenya bekerja adalah trial yang MEMANG hidup, apa pun produknya. */
    public function test_snapshot_merekam_masa_coba_yang_sedang_berjalan(): void
    {
        $this->app->make(TrialService::class)->startIfEligible('dlabsos-dkit');

        $snapshot = $this->gate()->snapshotToday();

        $this->assertCount(1, $snapshot->trials);
        $this->assertSame('dlabsos-dkit', $snapshot->trials[0]['product_id']);
        $this->assertNotNull($snapshot->trials[0]['days_left']);
        $this->assertFalse($snapshot->clock_suspicious);
    }

    public function test_rangkaian_hari_sehat_dihitung_berturut_turut_dan_terputus_oleh_hari_buruk(): void
    {
        Carbon::setTestNow('2026-08-13 09:00:00');
        $this->gate()->snapshotToday();
        Carbon::setTestNow('2026-08-14 09:00:00');
        $buruk = $this->gate()->snapshotToday();
        Carbon::setTestNow('2026-08-15 09:00:00');
        $this->gate()->snapshotToday();

        // Instalasi test kosong selalu terbaca `stale` (belum pernah ada sync
        // mesh sama sekali) — yang diuji di sini logika rangkaiannya, bukan
        // kesegaran forest, jadi ketiganya disehatkan dulu.
        GateSnapshot::query()->update(['stale' => false]);

        $this->assertSame(3, $this->gate()->summary()['healthy_streak_days']);

        // Satu hari buruk di tengah memutus rangkaian — tak boleh tenggelam di rata-rata.
        $buruk->update(['forked' => true]);

        $summary = $this->gate()->summary();
        $this->assertSame(1, $summary['healthy_streak_days']);
        $this->assertSame(3, $summary['observed_days']);
    }

    /**
     * Penjaga KEPUTUSAN, bukan logika (pola sama `CoreTrialConfigTest`).
     * Saat desktop terkunci, pertanyaan "mesinnya sendiri sehat atau tidak"
     * harus tetap bisa dijawab tanpa lisensi — itu alasan `metrics` ada di
     * daftar pemulihan, dan alasan itu mudah hilang diam-diam saat daftar
     * ini disunting lagi nanti.
     */
    public function test_widget_diagnosa_tetap_hidup_saat_desktop_terkunci(): void
    {
        $this->assertContains('metrics', (array) config('licensing.recovery_surfaces'));
        $this->assertNotContains('metrics', $this->gate()->simulate()['widgets']);
    }

    public function test_summary_melaporkan_gerbang_masih_mati(): void
    {
        $summary = $this->gate()->summary();

        $this->assertFalse($summary['armed'], 'core_gate tak boleh menyala karena mode observasi');
        $this->assertSame(config('licensing.core_gate'), $summary['armed']);
    }
}
