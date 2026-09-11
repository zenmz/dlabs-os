<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Route;
use Tests\TestCase;

/**
 * Middleware `license:{product_id}` sudah lama ada tapi belum pernah dipasang
 * di route produksi mana pun — itu menunggu potong core (lihat
 * config/licensing.php `core_gate`). Route di bawah didaftarkan khusus untuk
 * test supaya perilakunya tetap terkunci sekarang, bukan diasumsikan.
 */
class RequireLicenseMiddlewareTest extends TestCase
{
    use RefreshDatabase;

    private const PRODUCT = 'dlabsos-uji-middleware';

    protected function setUp(): void
    {
        parent::setUp();

        config(['licensing.trial_days' => ['default' => 0, self::PRODUCT => 14]]);

        Route::middleware('license:'.self::PRODUCT)
            ->get('/uji/premium', fn () => response()->json(['ok' => true]));
    }

    /**
     * Endpoint gerbang ada di luar proteksi CSRF (kernel memanggilnya lewat
     * fetch), jadi tanpa syarat header ini situs mana pun yang kebetulan dibuka
     * user bisa memicunya dengan POST sederhana — dan membakar masa coba sebuah
     * produk yang belum pernah dibuka.
     */
    public function test_gerbang_menolak_permintaan_tanpa_header_workspace(): void
    {
        $this->postJson('/api/licenses/decision/'.self::PRODUCT.'/require', [], [])
            ->assertStatus(403);

        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_gerbang_menerima_permintaan_dari_workspace(): void
    {
        $this->postJson('/api/licenses/decision/'.self::PRODUCT.'/require', [], [
            'X-Requested-With' => 'XMLHttpRequest',
        ])->assertOk()->assertJsonPath('status', 'trial');

        $this->assertDatabaseCount('license_trials', 1);
    }

    public function test_tanpa_entitlement_dan_tanpa_jatah_trial_ditolak_403(): void
    {
        config(['licensing.trial_days' => ['default' => 0]]);

        $this->getJson('/uji/premium')
            ->assertStatus(403)
            ->assertJsonPath('error', 'license_required')
            ->assertJsonPath('allowed', false);
    }

    public function test_entitlement_aktif_lolos(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-mid',
            'product_id' => self::PRODUCT,
            'node_pubkey' => str_repeat('bb', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Active->value,
            'effective_expiry' => null,
            'reason_code' => null,
        ]);

        $this->getJson('/uji/premium')->assertOk()->assertJsonPath('ok', true);
    }

    public function test_entitlement_revoked_ditolak(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-mid',
            'product_id' => self::PRODUCT,
            'node_pubkey' => str_repeat('bb', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Revoked->value,
            'effective_expiry' => null,
            'reason_code' => 'dicabut-penjual',
        ]);

        // Trial TIDAK boleh jadi pintu belakang untuk lisensi yang dicabut:
        // produk ini punya jatah 14 hari, tapi entitlement yang pernah ada dan
        // dicabut bukan alasan untuk memulai masa coba baru.
        $this->getJson('/uji/premium')->assertStatus(403);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_masa_coba_membuka_route_dan_dimulai_sekali(): void
    {
        $this->getJson('/uji/premium')->assertOk();
        $this->assertDatabaseCount('license_trials', 1);

        $started = TrialRecord::find(self::PRODUCT)->started_at;

        $this->getJson('/uji/premium')->assertOk();

        $this->assertDatabaseCount('license_trials', 1);
        $this->assertSame($started, TrialRecord::find(self::PRODUCT)->started_at);
    }

    public function test_masa_coba_habis_menutup_route(): void
    {
        $this->getJson('/uji/premium')->assertOk();

        $service = $this->app->make(TrialService::class);
        $record = TrialRecord::find(self::PRODUCT);
        $record->expires_at = time() - 1;
        $record->mac = (new \ReflectionMethod($service, 'macFor'))->invoke($service, $record);
        $record->save();

        $response = $this->getJson('/uji/premium')->assertStatus(403);

        $this->assertSame(TrialState::Expired->value, $response->json('status'));
    }
}
