<?php

namespace Tests\Feature\Licensing;

use App\Licensing\Runtime\GateSnapshot;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LicensingControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_status_mengembalikan_ringkasan_kosong_saat_store_kosong(): void
    {
        $response = $this->getJson('/api/licenses/status');

        $response->assertOk()->assertJson([
            'issuer_events_valid' => 0,
            'issuer_events_quarantined' => 0,
            'authority_events_valid' => 0,
            'authority_events_quarantined' => 0,
            'forked_issuers' => [],
            'forked_authorities' => [],
        ]);
    }

    /**
     * Daftar permukaan pemulihan hidup di SERVER (config), bukan sebagai
     * konstanta frontend yang bisa diubah lewat devtools — dan `GateReadiness`
     * memakai daftar yang sama untuk menghitung dampak pengarmiran.
     */
    public function test_status_mengirim_daftar_permukaan_pemulihan_dan_gerbang_masih_mati(): void
    {
        $response = $this->getJson('/api/licenses/status')->assertOk();

        $response->assertJson(['core_gate' => false]);
        $this->assertNotEmpty($response->json('recovery_surfaces'));
        $this->assertContains('dmarket', $response->json('recovery_surfaces'));
    }

    /** GET bebas efek samping: status tidak menulis baris snapshot (ADR-125). */
    public function test_status_bebas_efek_samping_dan_tidak_merekam_snapshot(): void
    {
        $this->getJson('/api/licenses/status')->assertOk();
        $this->getJson('/api/licenses/status')->assertOk();
        $this->getJson('/api/licenses/status')->assertOk();

        $this->assertSame(0, GateSnapshot::query()->count());
    }

    /** Mutasi eksplisit: POST snapshot merekam satu baris per hari secara idempoten. */
    public function test_snapshot_merekam_satu_snapshot_per_hari(): void
    {
        $this->postJson('/api/licenses/snapshot')->assertOk();
        $this->postJson('/api/licenses/snapshot')->assertOk();
        $this->postJson('/api/licenses/snapshot')->assertOk();

        $this->assertSame(1, GateSnapshot::query()->count());
    }

    /** Observasi boot: memuat shell desktop merekam snapshot harian. */
    public function test_desktop_index_merekam_snapshot_saat_boot(): void
    {
        $this->get('/')->assertOk();

        $this->assertSame(1, GateSnapshot::query()->count());
    }

    public function test_entitlement_absent_saat_belum_ada_cache(): void
    {
        $response = $this->getJson('/api/licenses/entitlements/plugin:foo');

        $response->assertOk()->assertJson(['state' => 'absent', 'product_id' => 'plugin:foo']);
    }

    public function test_entitlement_mengembalikan_cache_tersimpan(): void
    {
        EntitlementCacheRecord::create([
            'license_id' => 'lic-1', 'product_id' => 'plugin:foo', 'node_pubkey' => 'nodeA',
            'kind' => 'lifetime', 'state' => 'active', 'effective_expiry' => null, 'reason_code' => null,
        ]);

        $response = $this->getJson('/api/licenses/entitlements/plugin:foo');

        $response->assertOk()->assertJson(['license_id' => 'lic-1', 'state' => 'active']);
    }

    public function test_events_wajib_query_param_issuer(): void
    {
        $this->getJson('/api/licenses/events')->assertStatus(422);
    }

    public function test_events_mengembalikan_array_kosong_utk_issuer_tak_dikenal(): void
    {
        $this->getJson('/api/licenses/events?issuer=deadbeef')->assertOk()->assertJson([]);
    }
}
