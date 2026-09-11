<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\AuthorityEventBuilder;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyDraft;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyPublisher;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use RuntimeException;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Ceremony root 2-of-3 end-to-end lewat jalur Issuance (draft -> tiap
 * holder tandatangani signingBytes -> aggregate -> publish) — beda dari
 * `tests/Unit/DMarketLicensingKit/KeyVault/RootCeremonyTest.php` yang cuma
 * uji primitif aggregator/threshold murni; di sini kita buktikan
 * `RootCeremonyDraft`/`RootCeremonyPublisher` (Issuance) menghasilkan
 * `AuthorityEvent` root-authored VALID tersimpan di store lokal.
 */
class RootCeremonyIssuanceTest extends TestCase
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

        $p2pOk = Mockery::mock(P2pService::class);
        $p2pOk->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2pOk->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2pOk);
    }

    private function topupPayload(): array
    {
        return (new QuotaTopup('topup-root-1', 'reseller-1', 5, 2000, QuotaTopup::REASON_PROMOTION))->toArray();
    }

    public function test_draft_2_dari_3_share_aggregate_publish_menghasilkan_authority_event_valid(): void
    {
        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $requestId = 'req-root-ceremony-1';

        $draft = $this->app->make(RootCeremonyDraft::class);
        $entry = $draft->draft(AuthorityEvent::ACTION_QUOTA_TOPUP, $this->topupPayload(), $requestId, self::ROOT_EPOCH);

        $this->assertSame('pending', $entry->status);

        $unsignedEvent = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);
        $signingBytes = $unsignedEvent->signingBytes();

        // 2 dari 3 holder root menandatangani share-nya secara independen.
        $shareR1 = ['key_id' => 'r1', 'signature' => Canonical::sign($signingBytes, $this->seedHex(1))];
        $shareR2 = ['key_id' => 'r2', 'signature' => Canonical::sign($signingBytes, $this->seedHex(2))];

        $aggregated = RootCeremonyAggregator::aggregate([$shareR1, $shareR2], $policy->rootKeys, $signingBytes);
        $this->assertCount(2, $aggregated);

        $publisher = $this->app->make(RootCeremonyPublisher::class);
        $published = $publisher->publish($requestId, $aggregated, $policy);

        $this->assertTrue($published->isRootAuthored());
        $this->assertNull($published->authorityPubkey);
        $this->assertNotNull($published->rootSignatures);
        $this->assertCount(2, $published->rootSignatures);

        $stored = StoredAuthorityEvent::query()->find($published->eventHash());
        $this->assertNotNull($stored);
        $this->assertSame(StoredAuthorityEvent::STATUS_VALID, $stored->status);
        $this->assertSame(1, StoredAuthorityEvent::query()->count());
    }

    /**
     * Bug WS4 (kelas sama `catalog:catch-up`) — `feedAppend()` SENDIRI tak
     * men-subscribe node ke topic gossip; tanpa `feedSubscribe()` node
     * penerbit tak pernah jadi peer sync bagi buyer catch-up governance
     * forest. Assert eksplisit dgn mock STRICT — kalau baris
     * `feedSubscribe()` di `RootCeremonyPublisher` dihapus lagi, test ini
     * gagal keras.
     */
    public function test_publish_memicu_feed_subscribe_sebelum_feed_append(): void
    {
        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $requestId = 'req-root-ceremony-subscribe';

        $draft = $this->app->make(RootCeremonyDraft::class);
        $entry = $draft->draft(AuthorityEvent::ACTION_QUOTA_TOPUP, $this->topupPayload(), $requestId, self::ROOT_EPOCH);
        $unsignedEvent = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);
        $signingBytes = $unsignedEvent->signingBytes();

        $shareR1 = ['key_id' => 'r1', 'signature' => Canonical::sign($signingBytes, $this->seedHex(1))];
        $shareR2 = ['key_id' => 'r2', 'signature' => Canonical::sign($signingBytes, $this->seedHex(2))];
        $aggregated = RootCeremonyAggregator::aggregate([$shareR1, $shareR2], $policy->rootKeys, $signingBytes);

        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);
        $strictMock = Mockery::mock(P2pService::class);
        $strictMock->shouldReceive('feedSubscribe')->once()->with($feedId)->andReturn(['ok' => true]);
        $strictMock->shouldReceive('feedAppend')->once()->with($feedId, LicenseTopic::APP, Mockery::type('array'))->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $strictMock);

        $publisher = $this->app->make(RootCeremonyPublisher::class);
        $publisher->publish($requestId, $aggregated, $policy);
    }

    public function test_publish_dengan_share_kurang_dari_threshold_ditolak(): void
    {
        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $requestId = 'req-root-ceremony-2';

        $draft = $this->app->make(RootCeremonyDraft::class);
        $entry = $draft->draft(AuthorityEvent::ACTION_QUOTA_TOPUP, $this->topupPayload(), $requestId, self::ROOT_EPOCH);

        $unsignedEvent = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);
        $signingBytes = $unsignedEvent->signingBytes();

        // HANYA 1 dari 3 holder menandatangani -> di bawah threshold 2.
        $shareR1 = ['key_id' => 'r1', 'signature' => Canonical::sign($signingBytes, $this->seedHex(1))];

        $aggregated = RootCeremonyAggregator::aggregate([$shareR1], $policy->rootKeys, $signingBytes);
        $this->assertCount(1, $aggregated);

        $publisher = $this->app->make(RootCeremonyPublisher::class);

        try {
            $publisher->publish($requestId, $aggregated, $policy);
            $this->fail('Diharapkan RuntimeException karena share di bawah threshold (1 dari 2).');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('Threshold', $e->getMessage());
        }

        // Tak ada apa pun yg tersimpan (publish gagal sebelum ingest).
        $this->assertSame(0, StoredAuthorityEvent::query()->count());
    }
}
