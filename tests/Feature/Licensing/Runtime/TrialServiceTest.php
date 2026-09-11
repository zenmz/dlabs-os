<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\DB;
use Tests\TestCase;

class TrialServiceTest extends TestCase
{
    use RefreshDatabase;

    private const PRODUCT = 'dlabsos-uji-trial';

    protected function setUp(): void
    {
        parent::setUp();
        config(['licensing.trial_days' => ['default' => 0, self::PRODUCT => 30]]);
    }

    private function trials(): TrialService
    {
        return $this->app->make(TrialService::class);
    }

    public function test_start_membuat_trial_hidup_30_hari(): void
    {
        $evaluation = $this->trials()->startIfEligible(self::PRODUCT);

        $this->assertSame(TrialState::Active, $evaluation->state);
        $this->assertSame(30, $evaluation->daysLeft());
        $this->assertDatabaseCount('license_trials', 1);
    }

    public function test_start_tak_menawarkan_apa_apa_untuk_produk_tanpa_jatah(): void
    {
        $evaluation = $this->trials()->startIfEligible('produk-tanpa-jatah');

        $this->assertSame(TrialState::None, $evaluation->state);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_start_kedua_tak_memperpanjang_trial(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        // Trial sudah lewat: memanggil start lagi TIDAK boleh memberi jatah baru,
        // kalau tidak masa coba bisa diperbarui tanpa batas cuma dengan menutup
        // dan membuka window berkali-kali.
        TrialRecord::query()->update(['expires_at' => time() - 10]);
        $record = TrialRecord::find(self::PRODUCT);
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertSame(TrialState::Expired, $service->startIfEligible(self::PRODUCT)->state);
    }

    public function test_trial_habis_jadi_expired(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        $record = TrialRecord::find(self::PRODUCT);
        $record->started_at = time() - (31 * 86400);
        $record->expires_at = time() - 86400;
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertSame(TrialState::Expired, $service->evaluate(self::PRODUCT)->state);
    }

    /**
     * Serangannya: putar jam ke belakang supaya masa coba tak pernah habis.
     * Perhitungan memakai jam TERTINGGI yang pernah dilihat, jadi memundurkan
     * jam tak menambah sisa masa sedetik pun — dan tak perlu menolak apa pun.
     */
    public function test_memutar_jam_mundur_tak_memperpanjang_masa_coba(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        // High-water mark sudah melewati akhir masa coba (trial sebenarnya sudah
        // habis), lalu jam mesin dimundurkan jauh ke belakang.
        $record = TrialRecord::find(self::PRODUCT);
        $record->last_seen_wall_clock = $record->expires_at + 3600;
        $record->mac = $this->macOf($record);
        $record->save();

        $evaluation = $service->evaluate(self::PRODUCT);

        $this->assertSame(TrialState::Expired, $evaluation->state);
        $this->assertFalse($evaluation->allowsAccess());
        $this->assertTrue($evaluation->clockSuspicious);
    }

    /**
     * Lompatan jam ke DEPAN (NTP kacau, VM di-resume, user menyetel tanggal)
     * lalu dikoreksi tak boleh mengunci masa coba selamanya — dulu itu berarti
     * satu-satunya pemulihan adalah membuka sqlite.
     */
    public function test_jam_sempat_melompat_maju_lalu_dikoreksi_masih_bisa_dipakai(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        $record = TrialRecord::find(self::PRODUCT);
        $record->last_seen_wall_clock = time() + (5 * 86400); // masih di dalam masa coba 30 hari
        $record->mac = $this->macOf($record);
        $record->save();

        $evaluation = $service->evaluate(self::PRODUCT);

        $this->assertSame(TrialState::Active, $evaluation->state);
        $this->assertTrue($evaluation->allowsAccess());
        $this->assertTrue($evaluation->clockSuspicious, 'Jamnya tetap harus dilaporkan mencurigakan.');
    }

    public function test_geser_jam_dalam_toleransi_masih_aktif(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        $record = TrialRecord::find(self::PRODUCT);
        $record->last_seen_wall_clock = time() + 60;
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertSame(TrialState::Active, $service->evaluate(self::PRODUCT)->state);
    }

    public function test_baris_diutak_atik_tanpa_mac_baru_jadi_tampered(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        // Memperpanjang expires_at langsung di DB (atau menyalin baris dari mesin
        // lain) tak boleh lolos — MAC-nya mengikat seluruh field penentu.
        TrialRecord::query()->update(['expires_at' => time() + (999 * 86400)]);

        $evaluation = $service->evaluate(self::PRODUCT);

        $this->assertSame(TrialState::Tampered, $evaluation->state);
        $this->assertFalse($evaluation->allowsAccess());
    }

    public function test_high_water_mark_tak_bisa_dimundurkan_tanpa_merusak_mac(): void
    {
        $service = $this->trials();
        $service->startIfEligible(self::PRODUCT);

        TrialRecord::query()->update(['last_seen_wall_clock' => 1]);

        $this->assertSame(TrialState::Tampered, $service->evaluate(self::PRODUCT)->state);
    }

    public function test_entitlement_aktif_tak_memulai_trial(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-aktif',
            'product_id' => self::PRODUCT,
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Active->value,
            'effective_expiry' => null,
            'reason_code' => null,
        ]);

        $decision = $this->app->make(LicenseService::class)->require(self::PRODUCT);

        $this->assertTrue($decision->allowed);
        $this->assertSame('active', $decision->status);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_require_memulai_trial_dan_membuka_pintu(): void
    {
        $decision = $this->app->make(LicenseService::class)->require(self::PRODUCT);

        $this->assertTrue($decision->allowed);
        $this->assertSame('trial', $decision->status);
        $this->assertSame(30, $decision->trial['days_left']);
    }

    public function test_status_tak_pernah_memulai_trial(): void
    {
        $decision = $this->app->make(LicenseService::class)->status(self::PRODUCT);

        $this->assertFalse($decision->allowed);
        $this->assertSame('absent', $decision->status);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_allow_trial_false_menutup_pintu_walau_trial_hidup(): void
    {
        $service = $this->app->make(LicenseService::class);
        $service->require(self::PRODUCT);

        $decision = $service->require(self::PRODUCT, ['allow_trial' => false]);

        $this->assertFalse($decision->allowed);
        $this->assertSame('trial', $decision->trial['state']);
    }

    /**
     * Klik ganda pada LicenseGate: dua permintaan sama-sama melihat "belum ada
     * trial" lalu sama-sama menyisipkan baris ber-primary-key sama. Yang kalah
     * tak boleh melempar 500.
     */
    public function test_start_bersamaan_tak_melempar_saat_baris_didahului_pesaing(): void
    {
        $service = $this->trials();
        $disisipkan = false;

        // Sisipkan baris pesaing PERSIS sesudah SELECT pencarian lewat, sebelum
        // INSERT-nya sendiri jalan. Tanpa menyusup di celah itu, testnya cuma
        // memakai cabang "sudah ada" dan cabang catch-nya tak pernah tersentuh.
        DB::listen(function ($query) use (&$disisipkan) {
            if ($disisipkan || ! str_starts_with(strtolower($query->sql), 'select')) {
                return;
            }
            if (! str_contains($query->sql, 'license_trials')) {
                return;
            }
            $disisipkan = true;
            $this->trials()->startIfEligible(self::PRODUCT);
        });

        $evaluation = $service->startIfEligible(self::PRODUCT);

        $this->assertTrue($disisipkan, 'Pesaing tak pernah tersisip — testnya tak menguji apa pun.');
        $this->assertSame(TrialState::Active, $evaluation->state);
        $this->assertDatabaseCount('license_trials', 1);
    }

    public function test_jatah_dibatasi_30_hari(): void
    {
        config(['licensing.trial_days' => ['default' => 0, self::PRODUCT => 9999]]);

        $this->assertSame(TrialService::MAX_TRIAL_DAYS, $this->trials()->trialDaysFor(self::PRODUCT));
    }

    /** MAC ulang sesudah test memodifikasi baris — meniru penulisan sah TrialService. */
    private function macOf(TrialRecord $record): string
    {
        $method = new \ReflectionMethod(TrialService::class, 'macFor');

        return $method->invoke($this->trials(), $record);
    }
}
