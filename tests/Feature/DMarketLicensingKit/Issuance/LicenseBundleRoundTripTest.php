<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleAssembler;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleImporter;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * G4 — export dari satu store, import di store yang disimulasikan KOSONG
 * (tabel lokal di-wipe di tengah test) TANPA `P2pService` disentuh sama
 * sekali. `LicenseBundleImporter` sengaja tak inject `P2pService` di
 * constructor-nya (100% offline) — dibuktikan dgn bare Mockery mock yang
 * melempar kalau method APA PUN dipanggil.
 */
class LicenseBundleRoundTripTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        config(['licensing.root_policy' => [
            'epoch' => self::ROOT_EPOCH,
            'root_keys' => $policy->rootKeys,
            'threshold' => $policy->threshold,
            'valid_from' => $policy->validFrom,
            'valid_until' => $policy->validUntil,
        ]]);

        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));
    }

    private function bootstrapResellerCert(string $certId = 'reseller-1', int $holderSeed = 10, int $baseQuota = 5): ResellerCert
    {
        $cert = $this->resellerCert($certId, $holderSeed, $baseQuota, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, 'reseller', self::ROOT_EPOCH, self::ROOT_SEEDS);

        $authorityPipeline = $this->app->make(AuthorityIngestPipeline::class);
        $result = $authorityPipeline->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        return $cert;
    }

    public function test_bundle_export_lalu_import_offline_di_store_kosong(): void
    {
        // --- Store A: penerbitan biasa, P2pService no-op sukses -------------
        $p2pOk = Mockery::mock(P2pService::class);
        $p2pOk->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2pOk->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2pOk);

        $this->bootstrapResellerCert();
        $key = new UnlockedKey('reseller', $this->keypair(10)['public_hex'], $this->seedHex(10), 1000);

        $issueResult = $this->app->make(LicenseIssuanceService::class)->issue(
            issuerCertId: 'reseller-1',
            productId: 'plugin:foo',
            kind: LicensePayload::KIND_LIFETIME,
            nodePubkey: 'nodeA',
            effectiveExpiry: null,
            termsHash: str_repeat('cc', 32),
            orderRefHash: null,
            authorizationRefs: [],
            key: $key,
            now: 2000,
        );

        $payload = $issueResult['payload'];
        $this->assertNotNull($payload);

        $bundle = $this->app->make(LicenseBundleAssembler::class)->assemble(
            $payload->licenseId,
            [$payload->commitment() => $payload],
        );

        $this->assertSame($payload->licenseId, $bundle->payload->licenseId);
        $this->assertNotEmpty($bundle->relevantGovernanceEvents, 'Bundle wajib bawa cert-issue governance event supaya self-contained.');

        // --- Simulasikan store TERPISAH & KOSONG: wipe semua state lokal ---
        StoredIssuerEvent::query()->delete();
        StoredAuthorityEvent::query()->delete();
        EntitlementCacheRecord::query()->delete();
        LicenseBundleVaultRecord::query()->delete();

        $this->assertSame(0, StoredIssuerEvent::query()->count());
        $this->assertSame(0, StoredAuthorityEvent::query()->count());

        // P2pService HARUS tak pernah disentuh sama sekali selama import — bare mock
        // tanpa stub apa pun akan melempar BadMethodCallException kalau ada method
        // dipanggil.
        $this->app->instance(P2pService::class, Mockery::mock(P2pService::class));

        $importer = $this->app->make(LicenseBundleImporter::class);
        $entitlement = $importer->import($bundle, now: 2500);

        $this->assertTrue($entitlement->isActive());
        $this->assertSame($payload->licenseId, $entitlement->licenseId);
        $this->assertSame('plugin:foo', $entitlement->productId);
        $this->assertSame('nodeA', $entitlement->nodePubkey);
    }
}
