<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Events\P2pInboundEvent;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Listeners\LicenseBundleMailboxListener;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleAssembler;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleMailboxSender;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Fase 4 — sisi terima `LicenseBundle` via mailbox (`LicenseBundleMailboxListener`),
 * murni unit-level (frame `P2pInboundEvent` sintetis, TANPA daemon p2pd
 * nyata — itu smoke test 2-proses terpisah). Verifikasi: filter frame
 * type/app/msg_type tepat, decode+import sukses jalur bahagia, bundle
 * invalid tak menjatuhkan listener (log & lanjut, bukan exception lolos).
 */
class LicenseBundleMailboxTest extends TestCase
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

    /** @return array{0: array, 1: string} [frame_payload_json_array_form, license_id] */
    private function buildMailboxFramePayload(): array
    {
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
        $bundle = $this->app->make(LicenseBundleAssembler::class)->assemble(
            $payload->licenseId,
            [$payload->commitment() => $payload],
        );

        // Simulasikan store terpisah & kosong di sisi "penerima" — bersih total
        // sebelum listener diuji, supaya import benar-benar dari nol.
        StoredIssuerEvent::query()->delete();
        StoredAuthorityEvent::query()->delete();
        EntitlementCacheRecord::query()->delete();
        LicenseBundleVaultRecord::query()->delete();

        return [$bundle->toArray(), $payload->licenseId];
    }

    public function test_listener_import_bundle_dari_frame_mailbox_valid(): void
    {
        [$bundlePayload, $licenseId] = $this->buildMailboxFramePayload();

        $frame = [
            'type' => 'mailbox',
            'app' => LicenseTopic::APP,
            'msg_type' => LicenseBundleMailboxSender::MSG_TYPE,
            'id' => $bundlePayload['event']['event_id'] ?? 'irrelevant',
            'payload' => json_encode($bundlePayload),
        ];

        $listener = $this->app->make(LicenseBundleMailboxListener::class);
        $listener->handle(new P2pInboundEvent($frame));

        $this->assertSame(1, StoredIssuerEvent::query()->count());
        $record = EntitlementCacheRecord::query()->where('license_id', $licenseId)->first();
        $this->assertNotNull($record);
        $this->assertSame('active', $record->state);
        $this->assertSame('plugin:foo', $record->product_id);
    }

    public function test_listener_abaikan_frame_type_bukan_mailbox(): void
    {
        $listener = $this->app->make(LicenseBundleMailboxListener::class);
        $listener->handle(new P2pInboundEvent(['type' => 'feed', 'app' => LicenseTopic::APP]));

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_listener_abaikan_frame_app_lain(): void
    {
        $listener = $this->app->make(LicenseBundleMailboxListener::class);
        $listener->handle(new P2pInboundEvent([
            'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => 'query', 'id' => 'x', 'payload' => '{}',
        ]));

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_listener_abaikan_frame_msg_type_lain(): void
    {
        $listener = $this->app->make(LicenseBundleMailboxListener::class);
        $listener->handle(new P2pInboundEvent([
            'type' => 'mailbox', 'app' => LicenseTopic::APP, 'msg_type' => 'order-request', 'id' => 'x', 'payload' => '{}',
        ]));

        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_listener_bundle_invalid_tak_lempar_exception_keluar(): void
    {
        // payload JSON valid tapi field domain rusak (bundle tak self-contained:
        // tak ada relevant_governance_events sama sekali) — import() akan throw
        // di dalam, listener WAJIB menangkapnya sendiri (lihat docblock listener).
        $frame = [
            'type' => 'mailbox',
            'app' => LicenseTopic::APP,
            'msg_type' => LicenseBundleMailboxSender::MSG_TYPE,
            'id' => 'broken-1',
            'payload' => json_encode([
                'event' => [
                    'schema_version' => 1, 'network_id' => 'dlabsos-production-v1', 'event_id' => 'ev-x',
                    'issuer_pubkey' => $this->keypair(10)['public_hex'], 'issuer_cert_id' => 'reseller-1',
                    'sequence' => 1, 'prev_event_hash' => null, 'issue_counter' => 1, 'action' => 'issue',
                    'license_commitment' => str_repeat('ff', 32), 'replaces_commitment' => null,
                    'issued_at' => 2000, 'authorization_refs' => [], 'signature' => str_repeat('00', 64),
                ],
                'payload' => [
                    'schema_version' => 1, 'network_id' => 'dlabsos-production-v1', 'payload_type' => 'issue',
                    'commitment_salt' => str_repeat('aa', 32), 'license_id' => 'broken-license',
                    'product_id' => 'plugin:foo', 'kind' => 'lifetime', 'node_pubkey' => 'nodeA',
                    'issued_at' => 2000, 'effective_expiry' => null, 'terms_hash' => str_repeat('cc', 32),
                    'replaces_commitment' => null, 'order_ref_hash' => null, 'reason_code' => null,
                ],
                'issuer_cert_chain' => [],
                'authorization_objects' => [],
                'relevant_governance_events' => [], // sengaja kosong -> cert tak resolvable -> quarantine -> import() throw
                'prior_events' => [],
            ]),
        ];

        $listener = $this->app->make(LicenseBundleMailboxListener::class);

        // Tidak boleh melempar keluar dari handle() -- kalau ini fail dgn exception,
        // berarti listener belum menangkap sesuai desain.
        $listener->handle(new P2pInboundEvent($frame));

        // Event boleh tersimpan sbg quarantined (cert tak resolvable, pipeline
        // memang mencatatnya - itu bukan bug), tapi TIDAK BOLEH ada yg valid.
        $this->assertSame(
            0,
            StoredIssuerEvent::query()->where('status', StoredIssuerEvent::STATUS_VALID)->count(),
            'Event quarantine/invalid tak boleh tersimpan sbg valid.',
        );
    }
}
