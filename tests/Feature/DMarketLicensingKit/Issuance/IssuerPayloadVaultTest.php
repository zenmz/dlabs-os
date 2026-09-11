<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Node PENERBIT wajib menyimpan `LicensePayload` privat miliknya sendiri
 * (`license_bundle_vault`). Kalau tabel itu hanya ditulis
 * `LicenseBundleImporter` (sisi penerima), penerbit tak punya
 * payload apa pun untuk di-renew/revoke/migrate, dan `migrate()` selalu gagal
 * "chain putus" karena penelusuran `replaces_commitment` membaca vault ini.
 *
 * Test ini mengunci perilaku itu dari sisi hasil (renew & migrate BERHASIL
 * tanpa operator menyodorkan payload dari luar), bukan sekadar "ada baris
 * di tabel".
 */
class IssuerPayloadVaultTest extends TestCase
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

        $this->bootstrapResellerCert();
    }

    private function bootstrapResellerCert(string $certId = 'reseller-1', int $holderSeed = 10, int $baseQuota = 5): ResellerCert
    {
        $cert = $this->resellerCert($certId, $holderSeed, $baseQuota, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, 'reseller', self::ROOT_EPOCH, self::ROOT_SEEDS);

        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        return $cert;
    }

    private function key(int $holderSeed = 10): UnlockedKey
    {
        $keypair = $this->keypair($holderSeed);

        return new UnlockedKey('reseller', $keypair['public_hex'], $this->seedHex($holderSeed), 1000);
    }

    private function service(): LicenseIssuanceService
    {
        return $this->app->make(LicenseIssuanceService::class);
    }

    private function issue(int $now = 2000, string $kind = LicensePayload::KIND_SUBSCRIPTION): array
    {
        return $this->service()->issue(
            issuerCertId: 'reseller-1',
            productId: 'plugin:foo',
            kind: $kind,
            nodePubkey: 'nodeA',
            effectiveExpiry: $kind === LicensePayload::KIND_SUBSCRIPTION ? $now + 30 * 86400 : null,
            termsHash: str_repeat('cc', 32),
            orderRefHash: null,
            authorizationRefs: [],
            key: $this->key(),
            now: $now,
        );
    }

    public function test_issue_menyimpan_payload_privat_di_vault(): void
    {
        $result = $this->issue();

        $row = LicenseBundleVaultRecord::query()->find($result['payload']->commitment());
        $this->assertNotNull($row, 'payload penerbit tidak tersimpan di license_bundle_vault');
        $this->assertSame($result['payload']->licenseId, $row->license_id);
    }

    public function test_current_payload_bisa_diambil_lewat_license_id(): void
    {
        $result = $this->issue();

        $current = $this->service()->currentPayloadFor($result['payload']->licenseId);

        $this->assertNotNull($current);
        $this->assertSame($result['payload']->commitment(), $current->commitment());
    }

    public function test_renew_bisa_dijalankan_dari_payload_vault_saja(): void
    {
        $licenseId = $this->issue()['payload']->licenseId;

        // Persis yang dilakukan controller: TIDAK memegang hasil issue,
        // cuma tahu license_id-nya.
        $current = $this->service()->currentPayloadFor($licenseId);
        $renewed = $this->service()->renew($current, 30 * 86400, $this->key(), 3000);

        $this->assertNotNull($renewed['payload']);
        $this->assertSame($current->commitment(), $renewed['payload']->replacesCommitment);
        $this->assertNotNull(LicenseBundleVaultRecord::query()->find($renewed['payload']->commitment()));
    }

    public function test_current_payload_mengikuti_tip_setelah_renew(): void
    {
        $licenseId = $this->issue()['payload']->licenseId;
        $renewed = $this->service()->renew($this->service()->currentPayloadFor($licenseId), 30 * 86400, $this->key(), 3000);

        $current = $this->service()->currentPayloadFor($licenseId);

        $this->assertSame($renewed['payload']->commitment(), $current->commitment());
        $this->assertCount(2, $this->service()->payloadsFor($licenseId));
    }

    public function test_migrate_menelusuri_rantai_lewat_vault_tanpa_input_manual(): void
    {
        $licenseId = $this->issue()['payload']->licenseId;
        $this->service()->renew($this->service()->currentPayloadFor($licenseId), 30 * 86400, $this->key(), 3000);

        // Inilah yang dulu gagal "chain putus": migrate menelusuri
        // replaces_commitment lewat vault untuk menemukan penerbit ASLI.
        $migrated = $this->service()->migrate(
            currentPayload: $this->service()->currentPayloadFor($licenseId),
            newNodePubkey: 'nodeB',
            reasonCode: 'device_lost',
            requesterCertId: 'reseller-1',
            key: $this->key(),
            now: 4000,
        );

        $this->assertNotNull($migrated['payload']);
        $this->assertSame('nodeB', $migrated['payload']->nodePubkey);
    }

    public function test_penyimpanan_payload_idempoten_saat_retry_request_id_sama(): void
    {
        $args = [
            'issuerCertId' => 'reseller-1',
            'productId' => 'plugin:foo',
            'kind' => LicensePayload::KIND_LIFETIME,
            'nodePubkey' => 'nodeA',
            'effectiveExpiry' => null,
            'termsHash' => str_repeat('cc', 32),
            'orderRefHash' => null,
            'authorizationRefs' => [],
            'key' => $this->key(),
            'now' => 2000,
            'requestId' => 'req-idem-1',
        ];

        $this->service()->issue(...$args);
        $this->service()->issue(...$args);

        $this->assertSame(1, LicenseBundleVaultRecord::query()->count());
    }
}
