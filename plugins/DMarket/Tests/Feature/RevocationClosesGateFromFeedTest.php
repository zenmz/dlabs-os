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

/**
 * Gerbang pembeli setelah `license:revoke` — TANPA penjual mengirim ulang
 * `LicenseBundle`. Sebelum perbaikan ini, entitlement tetap `active` selamanya
 * karena cache cuma dihitung ulang saat bundle tiba lewat mailbox.
 */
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

    /** Pembeli memegang payload issue-nya sendiri — itulah satu-satunya payload yang pernah ia terima. */
    private function holdPayload(LicensePayload $payload): void
    {
        LicenseBundleVaultRecord::query()->create([
            'license_commitment' => $payload->commitment(),
            'license_id' => $payload->licenseId,
            'payload' => $payload->toArray(),
        ]);
    }

    public function test_revoke_dari_feed_menutup_gerbang_tanpa_bundle_dikirim_ulang(): void
    {
        $this->bootstrapReseller();

        $issue = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $issueEvent = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $issue);

        $this->deliver($issueEvent);
        $this->holdPayload($issue);
        app(EntitlementCacheUpdater::class)->recompute('lic-1', [$issue->commitment() => $issue], time());

        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        // Penjual mencabut. Yang menyeberang HANYA event publiknya — payload
        // revoke-nya tak pernah dikirim ke pembeli.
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

    /**
     * Pencabutan yang nyangkut quarantine tetap menutup gerbang begitu
     * parent-nya menyusul — sekaligus jalur "revoke di belakang renew yang
     * payload-nya tak pernah tiba", yang cuma bisa ditaut lewat rantai publik.
     */
    public function test_revoke_yang_lepas_dari_quarantine_ikut_menutup_gerbang(): void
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

        // Revoke mendahului parent-nya -> quarantine; gerbang masih terbuka.
        $this->deliver($revokeEvent);
        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        // Renew menyusul -> revoke lepas dari quarantine -> gerbang tertutup.
        $this->deliver($renewEvent);
        $this->assertFalse(app(LicenseService::class)->status('plugin:foo')->allowed);
    }

    /**
     * Revoke yang tiba SENDIRIAN, dengan renew di antaranya sudah tersimpan
     * dari sesi sebelumnya. Tak ada event lain di batch yang sama yang bisa
     * menautkannya ke lisensi ini — penautannya harus lewat penyusuran mundur
     * lebih dari satu langkah.
     */
    public function test_revoke_sendirian_di_belakang_renew_lama_tetap_menutup_gerbang(): void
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

        // Sesi sebelumnya: renew sudah masuk store, payload-nya tak pernah tiba.
        $this->deliver($renewEvent);
        $this->assertTrue(app(LicenseService::class)->status('plugin:foo')->allowed);

        $revoke = $this->licensePayload(LicensePayload::TYPE_REVOKE, 'lic-1', replaces: $renew->commitment(), salt: 'cc');
        $this->deliver($this->issuerEvent(
            10, 'reseller-1', 3, $renewEvent->eventHash(), IssuerEvent::ACTION_REVOKE, 1, $revoke,
            replaces: $renew->commitment(),
        ));

        $this->assertFalse(app(LicenseService::class)->status('plugin:foo')->allowed);
    }

    /** Pencabutan lisensi ORANG LAIN di feed yang sama tak boleh menyentuh lisensi node ini. */
    public function test_revoke_lisensi_lain_tak_menutup_gerbang_sendiri(): void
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
