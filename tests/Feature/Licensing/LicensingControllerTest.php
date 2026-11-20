<?php

namespace Tests\Feature\Licensing;

use App\Licensing\Runtime\GateSnapshot;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LicensingControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_status_returns_empty_summary_when_store_empty(): void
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

    // The recovery surface list lives on the SERVER (config), not as a devtools-editable frontend constant; GateReadiness uses the same list.
    public function test_status_sends_recovery_surface_list_and_gate_still_off(): void
    {
        $response = $this->getJson('/api/licenses/status')->assertOk();

        $response->assertJson(['core_gate' => false]);
        $this->assertNotEmpty($response->json('recovery_surfaces'));
        $this->assertContains('dmarket', $response->json('recovery_surfaces'));
    }

    /** Side-effect-free GET: status writes no snapshot row. */
    public function test_status_is_side_effect_free_and_records_no_snapshot(): void
    {
        $this->getJson('/api/licenses/status')->assertOk();
        $this->getJson('/api/licenses/status')->assertOk();
        $this->getJson('/api/licenses/status')->assertOk();

        $this->assertSame(0, GateSnapshot::query()->count());
    }

    /** Explicit mutation: POST snapshot records one row per day, idempotently. */
    public function test_snapshot_records_one_snapshot_per_day(): void
    {
        $this->postJson('/api/licenses/snapshot')->assertOk();
        $this->postJson('/api/licenses/snapshot')->assertOk();
        $this->postJson('/api/licenses/snapshot')->assertOk();

        $this->assertSame(1, GateSnapshot::query()->count());
    }

    /** Boot observation: loading the desktop shell records the daily snapshot. */
    public function test_desktop_index_records_snapshot_on_boot(): void
    {
        $this->get('/')->assertOk();

        $this->assertSame(1, GateSnapshot::query()->count());
    }

    public function test_entitlement_absent_when_no_cache_yet(): void
    {
        $response = $this->getJson('/api/licenses/entitlements/plugin:foo');

        $response->assertOk()->assertJson(['state' => 'absent', 'product_id' => 'plugin:foo']);
    }

    public function test_entitlement_returns_stored_cache(): void
    {
        EntitlementCacheRecord::create([
            'license_id' => 'lic-1', 'product_id' => 'plugin:foo', 'node_pubkey' => 'nodeA',
            'kind' => 'lifetime', 'state' => 'active', 'effective_expiry' => null, 'reason_code' => null,
        ]);

        $response = $this->getJson('/api/licenses/entitlements/plugin:foo');

        $response->assertOk()->assertJson(['license_id' => 'lic-1', 'state' => 'active']);
    }

    public function test_events_requires_issuer_query_param(): void
    {
        $this->getJson('/api/licenses/events')->assertStatus(422);
    }

    public function test_events_returns_empty_array_for_unknown_issuer(): void
    {
        $this->getJson('/api/licenses/events?issuer=deadbeef')->assertOk()->assertJson([]);
    }
}
