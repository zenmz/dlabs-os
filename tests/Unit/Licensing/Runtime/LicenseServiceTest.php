<?php

namespace Tests\Unit\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use PHPUnit\Framework\Attributes\DataProvider;
use Tests\TestCase;

class LicenseServiceTest extends TestCase
{
    use RefreshDatabase;

    private function makeService(): LicenseService
    {
        return new LicenseService($this->app->make(LicenseStore::class), $this->app->make(TrialService::class));
    }

    private function seedEntitlement(string $productId, EntitlementState $state, string $licenseId = 'lic-1'): void
    {
        EntitlementCacheRecord::query()->create([
            'license_id' => $licenseId,
            'product_id' => $productId,
            'node_pubkey' => str_repeat('aa', 32),
            'kind' => 'lifetime',
            'state' => $state->value,
            'effective_expiry' => null,
            'reason_code' => null,
        ]);
    }

    public function test_status_absent_ketika_tak_ada_record(): void
    {
        $decision = $this->makeService()->status('plugin:tak-ada');

        $this->assertSame('absent', $decision->status);
        $this->assertFalse($decision->allowed);
        $this->assertNull($decision->licenseId);
    }

    public function test_status_active_allowed_true(): void
    {
        $this->seedEntitlement('plugin:foo', EntitlementState::Active);

        $decision = $this->makeService()->status('plugin:foo');

        $this->assertSame('active', $decision->status);
        $this->assertTrue($decision->allowed);
        $this->assertSame('lic-1', $decision->licenseId);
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
    public function test_status_selain_active_tidak_allowed(EntitlementState $state): void
    {
        $this->seedEntitlement('plugin:foo', $state);

        $decision = $this->makeService()->status('plugin:foo');

        $this->assertSame($state->value, $decision->status);
        $this->assertFalse($decision->allowed);
    }

    /**
     * `allow_trial` tak menyulap trial dari udara: produk yang tak punya
     * jatah di `licensing.trial_days` (default 0) tetap tertutup.
     */
    public function test_require_tetap_absent_untuk_produk_tanpa_jatah_trial(): void
    {
        $decision = $this->makeService()->require('plugin:belum-ada', ['allow_trial' => true]);

        $this->assertSame('absent', $decision->status);
        $this->assertFalse($decision->allowed);
    }

    public function test_require_allowed_ketika_active(): void
    {
        $this->seedEntitlement('plugin:foo', EntitlementState::Active);

        $decision = $this->makeService()->require('plugin:foo');

        $this->assertTrue($decision->allowed);
    }
}
