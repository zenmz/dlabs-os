<?php

namespace Tests\Feature\Http;

use App\Licensing\License\EntitlementState;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Route;
use PHPUnit\Framework\Attributes\DataProvider;
use Tests\TestCase;

class RequireLicenseMiddlewareTest extends TestCase
{
    use RefreshDatabase;

    private const PRODUCT_ID = 'plugin:test-product';

    protected function setUp(): void
    {
        parent::setUp();

        Route::middleware('license:'.self::PRODUCT_ID)
            ->get('/__test/license-gated', fn () => response()->json(['ok' => true]));
    }

    private function seedEntitlement(EntitlementState $state): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => 'lic-test',
            'product_id' => self::PRODUCT_ID,
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => $state->value,
            'effective_expiry' => null,
            'reason_code' => null,
        ]);
    }

    public function test_lolos_ketika_entitlement_active(): void
    {
        $this->seedEntitlement(EntitlementState::Active);

        $this->getJson('/__test/license-gated')
            ->assertOk()
            ->assertJson(['ok' => true]);
    }

    public function test_ditolak_403_ketika_tak_ada_entitlement(): void
    {
        $response = $this->getJson('/__test/license-gated');

        $response->assertStatus(403);
        $response->assertJson([
            'error' => 'license_required',
            'product_id' => self::PRODUCT_ID,
            'status' => 'absent',
            'allowed' => false,
        ]);
    }

    /** @return array<string, array{0: EntitlementState}> */
    public static function notAllowedStates(): array
    {
        return [
            'expired' => [EntitlementState::Expired],
            'revoked' => [EntitlementState::Revoked],
            'quarantined' => [EntitlementState::Quarantined],
        ];
    }

    #[DataProvider('notAllowedStates')]
    public function test_ditolak_403_utk_status_selain_active(EntitlementState $state): void
    {
        $this->seedEntitlement($state);

        $response = $this->getJson('/__test/license-gated');

        $response->assertStatus(403);
        $response->assertJsonPath('status', $state->value);
        $response->assertJsonPath('allowed', false);
    }
}
