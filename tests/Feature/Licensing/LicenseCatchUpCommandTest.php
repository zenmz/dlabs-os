<?php

namespace Tests\Feature\Licensing;

use App\Console\Commands\LicenseCatchUpCommand;
use App\Licensing\DomainSeparation;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\WireCodec;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * `license:catch-up` — koreksi bug WS4 (sama persis `catalog:catch-up`):
 * SEBELUMNYA tak pernah panggil `P2pService::feedSubscribe()` sama sekali,
 * jadi node tak pernah eksplisit subscribe topic LicenseChain (gossip/sync
 * lintas host tak pernah jalan). Command ini tak punya test sebelumnya —
 * ditambah sekaligus dgn perbaikan.
 */
class LicenseCatchUpCommandTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private function bootstrapReseller(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        config(['licensing.root_policy.epoch' => 1, 'licensing.root_policy.threshold' => 2, 'licensing.root_policy.root_keys' => $policy->rootKeys]);
        $this->app->forgetInstance(RootPolicyResolver::class);

        $cert = $this->resellerCert('reseller-1', 10, 5, 1, [1, 2, 3]);
        $event = $this->certIssueEvent('ae-cert-reseller-1', 1, null, $cert, 'reseller', 1, [1, 2, 3]);
        app(AuthorityIngestPipeline::class)->ingest($event);
    }

    public function test_catch_up_subscribe_dgn_members_dari_kontak_lalu_ingest_issuer_event(): void
    {
        $this->bootstrapReseller();

        $payload = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload);

        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->once()->andReturn([['endpoint_id' => 'kontak-a']]);
        // Bug WS4: tanpa members, node subscribe pertama jadi "pulau" permanen di topic ini.
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['kontak-a'])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([['event_id' => 'evt-1']]);
        $p2p->shouldReceive('feedGet')->once()->with($feedId, 'evt-1')->andReturn(['payload' => WireCodec::encodeIssuerEvent($event)]);
        $this->app->instance(P2pService::class, $p2p);

        $this->artisan(LicenseCatchUpCommand::class)->assertSuccessful();

        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event->eventHash())->status);
    }

    public function test_catch_up_peer_eksplisit_menang_atas_kontak_dikenal(): void
    {
        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->never();
        $p2p->shouldReceive('feedSubscribe')->once()->with($feedId, ['endpoint-eksplisit'])->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedInventory')->once()->with($feedId)->andReturn([]);
        $this->app->instance(P2pService::class, $p2p);

        $this->artisan(LicenseCatchUpCommand::class, ['--peer' => ['endpoint-eksplisit']])->assertSuccessful();
    }
}
