<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Licensing\DomainSeparation;
use App\Licensing\License\Entitlement;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\EntitlementCacheUpdater;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\WireCodec;
use App\Listeners\LicenseFeedIngestListener;
use App\Plugins\DMarket\Order\Models\LicenseBundleVaultRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/** Buyer gate after `license:revoke` WITHOUT the seller resending the `LicenseBundle`: the entitlement cache must recompute from the public feed. */
class RevocationClosesGateFromFeedTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private function bootstrapReseller(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        config(['licensing.root_policy.epoch' => 1, 'licensing.root_policy.threshold' => 2, 'licensing.root_policy.root_keys' => $policy->rootKeys]);
        $this->app->forgetInstance(RootPolicyResolver::class);

        $cert = $this->resellerCert('reseller-1', 10, 5, 1, [1, 2, 3]);
        app(AuthorityIngestPipeline::class)->ingest(
            $this->certIssueEvent('ae-cert-reseller-1', 1, null, $cert, 'reseller', 1, [1, 2, 3]),
        );
    }

    private function deliver(IssuerEvent $event): void
    {
        app(LicenseFeedIngestListener::class)->handle(new P2pInboundEvent([
            'type' => 'feed',
            'app' => LicenseTopic::APP,
            'feed_id' => LicenseTopic::feedId(DomainSeparation::NETWORK_ID),
            'event_id' => $event->eventId,
            'seq' => $event->sequence,
            'sender' => 'penjual',
            'payload' => base64_encode(json_encode(WireCodec::encodeIssuerEvent($event))),
        ]));
    }

    /** The buyer holds its own issue payload, the only payload it ever received. */
    private function holdPayload(LicensePayload $payload): void
    {
        LicenseBundleVaultRecord::query()->create([
            'license_commitment' => $payload->commitment(),
            'license_id' => $payload->licenseId,
            'payload' => $payload->toArray(),
        ]);
    }

    public function test_revoke_from_feed_closes_gate_without_bundle_resend(): void
    {
        $this->bootstrapReseller();

        $issue = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $issueEvent = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $issue);

        $this->deliver($issueEvent);
        $this->holdPayload($issue);
        app(EntitlementCacheUpdater::class)->recompute('lic-1', [$issue->commitment() => $issue], time());

        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        // The seller revokes; only the public event crosses, never the revoke payload.
        $revoke = $this->licensePayload(LicensePayload::TYPE_REVOKE, 'lic-1', replaces: $issue->commitment(), salt: 'bb');
        $this->deliver($this->issuerEvent(
            10, 'reseller-1', 2, $issueEvent->eventHash(), IssuerEvent::ACTION_REVOKE, 1, $revoke,
            replaces: $issue->commitment(),
        ));

        $decision = app(LicenseService::class)->status('plugin:foo');

        $this->assertFalse($decision->allowed);
        $this->assertSame('revoked', $decision->status);
        $this->assertSame(Entitlement::REASON_REVOKED_FEED_ONLY, EntitlementCacheRecord::find('lic-1')->reason_code);
    }

    // A revoke stuck in quarantine still closes the gate once its parent arrives (also the "revoke behind a renew whose payload never arrived" path).
    public function test_revoke_released_from_quarantine_also_closes_gate(): void
    {
        $this->bootstrapReseller();

        $issue = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $issueEvent = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $issue);

        $this->deliver($issueEvent);
        $this->holdPayload($issue);
        app(EntitlementCacheUpdater::class)->recompute('lic-1', [$issue->commitment() => $issue], time());

        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        $renew = $this->licensePayload(LicensePayload::TYPE_RENEW, 'lic-1', replaces: $issue->commitment(), salt: 'bb');
        $renewEvent = $this->issuerEvent(
            10, 'reseller-1', 2, $issueEvent->eventHash(), IssuerEvent::ACTION_RENEW, 1, $renew,
            replaces: $issue->commitment(),
        );

        $revoke = $this->licensePayload(LicensePayload::TYPE_REVOKE, 'lic-1', replaces: $renew->commitment(), salt: 'cc');
        $revokeEvent = $this->issuerEvent(
            10, 'reseller-1', 3, $renewEvent->eventHash(), IssuerEvent::ACTION_REVOKE, 1, $revoke,
            replaces: $renew->commitment(),
        );

        // The revoke precedes its parent -> quarantine; the gate is still open.
        $this->deliver($revokeEvent);
        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        // The renew follows -> the revoke leaves quarantine -> the gate closes.
        $this->deliver($renewEvent);
        $this->assertFalse(app(LicenseService::class)->status('plugin:foo')->allowed);
    }

    // A revoke arriving ALONE with an intermediate renew already stored: linking needs a multi-step backward walk.
    public function test_lone_revoke_behind_an_old_renew_still_closes_gate(): void
    {
        $this->bootstrapReseller();

        $issue = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $issueEvent = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $issue);

        $this->deliver($issueEvent);
        $this->holdPayload($issue);
        app(EntitlementCacheUpdater::class)->recompute('lic-1', [$issue->commitment() => $issue], time());

        $renew = $this->licensePayload(LicensePayload::TYPE_RENEW, 'lic-1', replaces: $issue->commitment(), salt: 'bb');
        $renewEvent = $this->issuerEvent(
            10, 'reseller-1', 2, $issueEvent->eventHash(), IssuerEvent::ACTION_RENEW, 1, $renew,
            replaces: $issue->commitment(),
        );

        // Earlier session: the renew is already in the store, its payload never arrived.
        $this->deliver($renewEvent);
        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        $revoke = $this->licensePayload(LicensePayload::TYPE_REVOKE, 'lic-1', replaces: $renew->commitment(), salt: 'cc');
        $this->deliver($this->issuerEvent(
            10, 'reseller-1', 3, $renewEvent->eventHash(), IssuerEvent::ACTION_REVOKE, 1, $revoke,
            replaces: $renew->commitment(),
        ));

        $this->assertFalse(app(LicenseService::class)->status('plugin:foo')->allowed);
    }

    /** Revoking SOMEONE ELSE'S license on the same feed must not touch this node's license. */
    public function test_revoking_another_license_does_not_close_own_gate(): void
    {
        $this->bootstrapReseller();

        $mine = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $mineEvent = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $mine);

        $theirs = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-2', nodePubkey: 'nodeB', salt: 'dd');
        $theirsEvent = $this->issuerEvent(10, 'reseller-1', 2, $mineEvent->eventHash(), IssuerEvent::ACTION_ISSUE, 2, $theirs);

        $this->deliver($mineEvent);
        $this->deliver($theirsEvent);
        $this->holdPayload($mine);
        app(EntitlementCacheUpdater::class)->recompute('lic-1', [$mine->commitment() => $mine], time());

        $theirsRevoke = $this->licensePayload(LicensePayload::TYPE_REVOKE, 'lic-2', replaces: $theirs->commitment(), salt: 'ee');
        $this->deliver($this->issuerEvent(
            10, 'reseller-1', 3, $theirsEvent->eventHash(), IssuerEvent::ACTION_REVOKE, 2, $theirsRevoke,
            replaces: $theirs->commitment(),
        ));

        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);
    }
}
