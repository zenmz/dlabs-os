<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\CascadeRevoke;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\GovernanceIssuanceService;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Foundation\Testing\RefreshDatabase;
use InvalidArgumentException;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Verifikasi Fase 3 Langkah 2 poin 6 — `GovernanceIssuanceService`
 * (dipanggil DMarketAdmin): top-up idempoten (G3), cascade non-`all`
 * jalan via signer-authored, cascade `all` DITOLAK di jalur ini (wajib
 * root ceremony — lihat RootCeremonyIssuanceTest).
 */
class GovernanceIssuanceServiceTest extends TestCase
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

        $mock = Mockery::mock(P2pService::class);
        $mock->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $mock->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $mock);
    }

    private function bootstrapAdminCert(string $certId = 'admin-1', int $holderSeed = 20): OperationalSignerCert
    {
        $cert = $this->operationalCert($certId, $holderSeed, [
            Capability::ResellerTopup->value,
            Capability::ResellerRevokeCascade->value,
        ], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, 'operational-signer', self::ROOT_EPOCH, self::ROOT_SEEDS);

        $authorityPipeline = $this->app->make(AuthorityIngestPipeline::class);
        $result = $authorityPipeline->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        return $cert;
    }

    private function adminKey(int $holderSeed = 20): UnlockedKey
    {
        $keypair = $this->keypair($holderSeed);

        return new UnlockedKey('operational-admin', $keypair['public_hex'], $this->seedHex($holderSeed), 1000);
    }

    public function test_topup_idempoten_duplicate_request_tidak_dihitung_dua_kali(): void
    {
        $this->bootstrapAdminCert();
        $key = $this->adminKey();
        $service = $this->app->make(GovernanceIssuanceService::class);

        $requestId = 'topup-req-1';

        $first = $service->topup('reseller-1', 5, 'prepaid-credit', $key, 'admin-1', 2000, $requestId);
        $second = $service->topup('reseller-1', 5, 'prepaid-credit', $key, 'admin-1', 2000, $requestId);

        $this->assertSame($first->eventHash(), $second->eventHash());
        $this->assertSame(
            1,
            StoredAuthorityEvent::query()->where('action', AuthorityEvent::ACTION_QUOTA_TOPUP)->count(),
        );
    }

    public function test_cascade_revoke_mode_none_jalan_via_signer_authored(): void
    {
        $this->bootstrapAdminCert();
        $key = $this->adminKey();
        $service = $this->app->make(GovernanceIssuanceService::class);

        $event = $service->cascadeRevoke(
            'reseller-1', CascadeRevoke::MODE_NONE, null, null, 'fraud',
            $key, 'admin-1', 2000,
        );

        $this->assertSame(AuthorityEvent::ACTION_CASCADE_REVOKE, $event->action);
        $this->assertSame(
            1,
            StoredAuthorityEvent::query()->where('action', AuthorityEvent::ACTION_CASCADE_REVOKE)->count(),
        );
    }

    public function test_cascade_revoke_mode_from_issue_counter_jalan(): void
    {
        $this->bootstrapAdminCert();
        $key = $this->adminKey();
        $service = $this->app->make(GovernanceIssuanceService::class);

        $event = $service->cascadeRevoke(
            'reseller-1', CascadeRevoke::MODE_FROM_ISSUE_COUNTER, 3, null, 'fraud',
            $key, 'admin-1', 2000,
        );

        $this->assertSame(AuthorityEvent::ACTION_CASCADE_REVOKE, $event->action);
    }

    /**
     * Bug WS4 (kelas sama `catalog:catch-up`) — `feedAppend()` SENDIRI tak
     * men-subscribe node ke topic gossip; tanpa `feedSubscribe()` node
     * penerbit tak pernah jadi peer sync bagi buyer catch-up. Assert
     * eksplisit dgn mock STRICT (bukan lenient setUp) — kalau baris
     * `feedSubscribe()` di `GovernanceIssuanceService` dihapus lagi, test
     * ini gagal keras (bukan cuma lolos diam-diam).
     */
    public function test_cascade_revoke_memicu_feed_subscribe_sebelum_feed_append(): void
    {
        $this->bootstrapAdminCert();
        $key = $this->adminKey();

        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);
        $strictMock = Mockery::mock(P2pService::class);
        $strictMock->shouldReceive('feedSubscribe')->once()->with($feedId)->andReturn(['ok' => true]);
        $strictMock->shouldReceive('feedAppend')->once()->with($feedId, LicenseTopic::APP, Mockery::type('array'))->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $strictMock);

        $service = $this->app->make(GovernanceIssuanceService::class);
        $service->cascadeRevoke('reseller-1', CascadeRevoke::MODE_NONE, null, null, 'fraud', $key, 'admin-1', 2000);
    }

    public function test_cascade_revoke_mode_all_ditolak_walau_cert_punya_capability(): void
    {
        // G3: "Cascade all tanpa threshold root signatures ditolak walau cert punya reseller.revoke.cascade."
        $this->bootstrapAdminCert();
        $key = $this->adminKey();
        $service = $this->app->make(GovernanceIssuanceService::class);

        $this->expectException(InvalidArgumentException::class);

        $service->cascadeRevoke(
            'reseller-1', CascadeRevoke::MODE_ALL, null, null, 'fraud',
            $key, 'admin-1', 2000,
        );
    }
}
