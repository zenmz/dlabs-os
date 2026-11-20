<?php

namespace Tests\Feature\Licensing;

use App\Events\P2pInboundEvent;
use App\Licensing\DomainSeparation;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\WireCodec;
use App\Listeners\LicenseFeedIngestListener;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

class LicenseFeedIngestListenerTest extends TestCase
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

    private function feedFrame(array $wireEnvelope): array
    {
        return [
            'type' => 'feed',
            'app' => LicenseTopic::APP,
            'feed_id' => LicenseTopic::feedId(DomainSeparation::NETWORK_ID),
            'event_id' => 'kernel-event-id-irrelevant',
            'seq' => 1,
            'sender' => 'irrelevant',
            'payload' => base64_encode(json_encode($wireEnvelope)),
        ];
    }

    public function test_listener_ignores_event_type_other_than_feed(): void
    {
        $listener = app(LicenseFeedIngestListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'message', 'app' => LicenseTopic::APP]));

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_listener_ignores_mismatched_app_or_feed_id(): void
    {
        $listener = app(LicenseFeedIngestListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'feed', 'app' => 'bukan-dmarket-license', 'feed_id' => 'x', 'payload' => '']));

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_listener_ingests_valid_issuer_event_from_feed_frame(): void
    {
        $this->bootstrapReseller();

        $payload = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload);

        $frame = $this->feedFrame(WireCodec::encodeIssuerEvent($event));

        app(LicenseFeedIngestListener::class)->handle(new P2pInboundEvent($frame));

        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event->eventHash())->status);
    }

    public function test_listener_reprocesses_quarantine_after_parent_arrives(): void
    {
        $this->bootstrapReseller();

        $payload1 = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event1 = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload1);
        $payload2 = $this->licensePayload(LicensePayload::TYPE_RENEW, 'lic-1', replaces: $payload1->commitment(), salt: 'bb');
        $event2 = $this->issuerEvent(10, 'reseller-1', 2, $event1->eventHash(), IssuerEvent::ACTION_RENEW, 1, $payload2, replaces: $payload1->commitment());

        $listener = app(LicenseFeedIngestListener::class);

        // Child first -> quarantine.
        $listener->handle(new P2pInboundEvent($this->feedFrame(WireCodec::encodeIssuerEvent($event2))));
        $this->assertSame(StoredIssuerEvent::STATUS_QUARANTINED, StoredIssuerEvent::find($event2->eventHash())->status);

        // Parent arrives -> listener reprocesses quarantine at the end of handle().
        $listener->handle(new P2pInboundEvent($this->feedFrame(WireCodec::encodeIssuerEvent($event1))));

        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event1->eventHash())->status);
        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event2->eventHash())->status);
    }
}
