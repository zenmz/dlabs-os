<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use RuntimeException;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Verifikasi Fase 3 Langkah 2 poin 5 — orkestrasi penerbit
 * (`LicenseIssuanceService`): happy path issue->renew->revoke, DAN yang
 * paling penting: idempotency journal write-ahead thd crash-simulation di
 * dua titik (retry request_id sama sebelum publish, & P2pService gagal
 * sekali lalu retry sukses).
 */
class LicenseIssuanceServiceTest extends TestCase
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

        // Rebind singleton supaya benar-benar pakai config di atas (bukan resolusi lama).
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $this->mockP2pSuccess();
    }

    private function mockP2pSuccess(): void
    {
        $mock = Mockery::mock(P2pService::class);
        $mock->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $mock->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $mock);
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

    private function resellerKey(int $holderSeed = 10): UnlockedKey
    {
        $keypair = $this->keypair($holderSeed);

        return new UnlockedKey('reseller', $keypair['public_hex'], $this->seedHex($holderSeed), 1000);
    }

    public function test_happy_path_issue_renew_revoke(): void
    {
        $this->bootstrapResellerCert();
        $key = $this->resellerKey();

        $issueResult = $this->app->make(LicenseIssuanceService::class)->issue(
            issuerCertId: 'reseller-1',
            productId: 'plugin:foo',
            kind: LicensePayload::KIND_SUBSCRIPTION,
            nodePubkey: 'nodeA',
            effectiveExpiry: 2000 + 30 * 86400,
            termsHash: str_repeat('cc', 32),
            orderRefHash: null,
            authorizationRefs: [],
            key: $key,
            now: 2000,
        );

        $this->assertSame(1, StoredIssuerEvent::query()->count());
        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($issueResult['event']->eventHash())->status);
        $this->assertNotNull($issueResult['payload']);

        $renewResult = $this->app->make(LicenseIssuanceService::class)->renew(
            currentPayload: $issueResult['payload'],
            additionalTermSeconds: 30 * 86400,
            key: $key,
            now: 3000,
        );

        $this->assertSame(2, StoredIssuerEvent::query()->count());
        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($renewResult['event']->eventHash())->status);
        $this->assertNotNull($renewResult['payload']);

        $revokeResult = $this->app->make(LicenseIssuanceService::class)->revoke(
            currentPayload: $renewResult['payload'],
            reasonCode: 'requested_by_customer',
            key: $key,
            now: 4000,
        );

        $this->assertSame(3, StoredIssuerEvent::query()->count());
        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($revokeResult['event']->eventHash())->status);
    }

    public function test_crash_sim_retry_request_id_sama_sebelum_publish_tidak_dobel(): void
    {
        $this->bootstrapResellerCert();
        $key = $this->resellerKey();
        $requestId = 'req-crash-1';

        $args = [
            'issuerCertId' => 'reseller-1',
            'productId' => 'plugin:foo',
            'kind' => LicensePayload::KIND_LIFETIME,
            'nodePubkey' => 'nodeA',
            'effectiveExpiry' => null,
            'termsHash' => str_repeat('cc', 32),
            'orderRefHash' => null,
            'authorizationRefs' => [],
            'key' => $key,
            'now' => 2000,
            'requestId' => $requestId,
        ];

        $service = $this->app->make(LicenseIssuanceService::class);
        $first = $service->issue(...$args);
        $second = $service->issue(...$args);

        $this->assertSame(1, StoredIssuerEvent::query()->count());
        $this->assertSame($first['event']->eventHash(), $second['event']->eventHash());
    }

    public function test_crash_sim_p2p_gagal_sekali_lalu_retry_sukses(): void
    {
        $this->bootstrapResellerCert();
        $key = $this->resellerKey();
        $requestId = 'req-crash-2';

        $args = [
            'issuerCertId' => 'reseller-1',
            'productId' => 'plugin:foo',
            'kind' => LicensePayload::KIND_LIFETIME,
            'nodePubkey' => 'nodeA',
            'effectiveExpiry' => null,
            'termsHash' => str_repeat('cc', 32),
            'orderRefHash' => null,
            'authorizationRefs' => [],
            'key' => $key,
            'now' => 2000,
            'requestId' => $requestId,
        ];

        $failingMock = Mockery::mock(P2pService::class);
        $failingMock->shouldReceive('feedSubscribe')->once()->andReturn(['ok' => true]);
        $failingMock->shouldReceive('feedAppend')->once()->andThrow(new RuntimeException('daemon p2p tak terjangkau'));
        $this->app->instance(P2pService::class, $failingMock);

        $failedAttemptEventHash = null;
        try {
            $this->app->make(LicenseIssuanceService::class)->issue(...$args);
            $this->fail('Diharapkan RuntimeException dari P2pService::feedAppend dipropagasikan, bukan ditelan.');
        } catch (RuntimeException $e) {
            $this->assertSame('daemon p2p tak terjangkau', $e->getMessage());
        }

        // Ingest lokal SUDAH terjadi (sebelum feedAppend) meski broadcast gagal — ini
        // desain yang wajar (event tetap valid lokal), buktikan hanya SATU row.
        $this->assertSame(1, StoredIssuerEvent::query()->count());
        $storedAfterFailure = StoredIssuerEvent::query()->first();
        $this->assertSame(StoredIssuerEvent::STATUS_VALID, $storedAfterFailure->status);
        $failedAttemptEventHash = $storedAfterFailure->event_hash;

        $succeedingMock = Mockery::mock(P2pService::class);
        $succeedingMock->shouldReceive('feedSubscribe')->once()->andReturn(['ok' => true]);
        $succeedingMock->shouldReceive('feedAppend')->once()->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $succeedingMock);

        $retryResult = $this->app->make(LicenseIssuanceService::class)->issue(...$args);

        $this->assertSame(1, StoredIssuerEvent::query()->count());
        $this->assertSame($failedAttemptEventHash, $retryResult['event']->eventHash());
    }
}
