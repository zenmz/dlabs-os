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

/** `license:{product_id}` is not on any production route yet; these test-only routes lock its behaviour now. */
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

    // The gate endpoint is outside CSRF protection, so without the header requirement any site could trigger it with a simple POST.
    public function test_gate_rejects_request_without_workspace_header(): void
    {
        $this->postJson('/api/licenses/decision/'.self::PRODUCT.'/require', [], [])
            ->assertStatus(403);

        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_gate_accepts_request_from_workspace(): void
    {
        $this->postJson('/api/licenses/decision/'.self::PRODUCT.'/require', [], [
            'X-Requested-With' => 'XMLHttpRequest',
        ])->assertOk()->assertJsonPath('status', 'trial');

        $this->assertDatabaseCount('license_trials', 1);
    }

    public function test_without_entitlement_and_without_trial_allowance_rejected_403(): void
    {
        config(['licensing.trial_days' => ['default' => 0]]);

        $this->getJson('/uji/premium')
            ->assertStatus(403)
            ->assertJsonPath('error', 'license_required')
            ->assertJsonPath('allowed', false);
    }

    public function test_active_entitlement_passes(): void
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

    public function test_revoked_entitlement_rejected(): void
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

        // Trial must not be a backdoor for a revoked license: a previously existing, revoked entitlement is no reason to start a new trial.
        $this->getJson('/uji/premium')->assertStatus(403);
        $this->assertDatabaseCount('license_trials', 0);
    }

    public function test_trial_opens_route_and_starts_once(): void
    {
        $this->getJson('/uji/premium')->assertOk();
        $this->assertDatabaseCount('license_trials', 1);

        $started = TrialRecord::find(self::PRODUCT)->started_at;

        $this->getJson('/uji/premium')->assertOk();

        $this->assertDatabaseCount('license_trials', 1);
        $this->assertSame($started, TrialRecord::find(self::PRODUCT)->started_at);
    }

    public function test_expired_trial_closes_route(): void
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
