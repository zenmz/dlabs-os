<?php

namespace Tests\Feature\Http;

use App\Licensing\License\EntitlementState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LicensingDecisionEndpointTest extends TestCase
{
    use RefreshDatabase;

    public function test_decision_absent_ketika_tak_ada_entitlement(): void
    {
        $this->getJson('/api/licenses/decision/plugin:tak-ada')
            ->assertOk()
            ->assertJson([
                'product_id' => 'plugin:tak-ada',
                'status' => 'absent',
                'allowed' => false,
            ]);
    }

    public function test_decision_active_allowed_true(): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-1',
            'product_id' => 'plugin:foo',
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => EntitlementState::Active->value,
            'effective_expiry' => null,
            'reason_code' => null,
        ]);

        $this->getJson('/api/licenses/decision/plugin:foo')
            ->assertOk()
            ->assertJson([
                'product_id' => 'plugin:foo',
                'status' => 'active',
                'allowed' => true,
                'license_id' => 'lic-1',
            ]);
    }
}
