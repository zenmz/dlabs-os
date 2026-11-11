<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use ReflectionMethod;
use Tests\TestCase;

class CoreGateEnforcementSimulationTest extends TestCase
{
    use RefreshDatabase;

    private const CORE = 'dlabsos-core';

    private function license(): LicenseService
    {
        return $this->app->make(LicenseService::class);
    }

    private function trials(): TrialService
    {
        return $this->app->make(TrialService::class);
    }

    private function macOf(TrialRecord $record): string
    {
        $method = new ReflectionMethod(TrialService::class, 'macFor');

        return $method->invoke($this->trials(), $record);
    }

    public function test_trial_core_dimulai_otomatis_30_hari_saat_pertama_kali_direquire(): void
    {
        // Sebelum require: status adalah absent / none
        $initialStatus = $this->license()->status(self::CORE);
        $this->assertFalse($initialStatus->allowed);
        $this->assertSame(EntitlementState::Absent->value, $initialStatus->status);

        // Require memicu startIfEligible
        $decision = $this->license()->require(self::CORE);
        $this->assertTrue($decision->allowed);
        $this->assertSame(TrialState::Active->value, $decision->status);
        $this->assertNotNull($decision->trial);
        $this->assertSame(30, $decision->trial['days_left']);
    }

    public function test_transisi_waktu_masa_coba_hingga_kedaluwarsa(): void
    {
        $this->license()->require(self::CORE);

        // Simulasikan hari ke-15 (sisa 15 hari)
        $record = TrialRecord::find(self::CORE);
        $this->assertNotNull($record);
        $record->expires_at = time() + (15 * 86400);
        $record->mac = $this->macOf($record);
        $record->save();

        $day15 = $this->license()->status(self::CORE);
        $this->assertTrue($day15->allowed);
        $this->assertSame(TrialState::Active->value, $day15->status);
        $this->assertSame(15, $day15->trial['days_left']);

        // Simulasikan kedaluwarsa (expires_at 10 detik di masa lalu)
        $record->expires_at = time() - 10;
        $record->mac = $this->macOf($record);
        $record->save();

        $expired = $this->license()->status(self::CORE);
        $this->assertFalse($expired->allowed);
        $this->assertSame(TrialState::Expired->value, $expired->status);
    }

    public function test_deteksi_dan_penolakan_manipulasi_jam_mundur(): void
    {
        $this->license()->require(self::CORE);

        // Simulasikan high-water mark pernah mencatat waktu 1 jam di masa depan
        $record = TrialRecord::find(self::CORE);
        $record->last_seen_wall_clock = time() + 3600;
        $record->mac = $this->macOf($record);
        $record->save();

        $suspicious = $this->license()->status(self::CORE);
        $this->assertTrue($suspicious->trial['clock_suspicious'] ?? false);
    }

    public function test_permukaan_pemulihan_tidak_terdampak_oleh_penguncian_core(): void
    {
        config(['licensing.core_gate' => true]);

        $gate = $this->app->make(GateReadiness::class);
        $simulation = $gate->simulate();
        $recovery = (array) config('licensing.recovery_surfaces');

        // Pastikan tidak ada satupun recovery surface yang masuk ke daftar yang akan diblokir
        foreach ($recovery as $slug) {
            $this->assertNotContains($slug, $simulation['slugs']);
        }

        // Endpoint pemulihan dasar tetap melayani request
        $response = $this->getJson('/api/licenses/status');
        $response->assertOk();
        $response->assertJsonPath('core_gate', true);
    }

    public function test_pemulihan_seketika_setelah_lisensi_sah_aktif(): void
    {
        $this->license()->require(self::CORE);

        // Habiskan masa coba
        $record = TrialRecord::find(self::CORE);
        $record->expires_at = time() - 10;
        $record->mac = $this->macOf($record);
        $record->save();

        $this->assertFalse($this->license()->status(self::CORE)->allowed);

        // Simulasikan pendaftaran entitlement sah di LicenseStore
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-genesis-core-001',
            'product_id' => self::CORE,
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Active->value,
            'effective_expiry' => null,
            'reason_code' => 'genesis_key',
        ]);

        // Gerbang seketika terbuka tanpa masa coba
        $recovered = $this->license()->require(self::CORE);
        $this->assertTrue($recovered->allowed);
        $this->assertSame(EntitlementState::Active->value, $recovered->status);
        $this->assertSame('lic-genesis-core-001', $recovered->licenseId);
    }
}
