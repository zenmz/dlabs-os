<?php

namespace Tests\Feature\Http;

use App\Licensing\Capability;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\CascadeRevoke;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * DMarketResellerAdminController — panel admin "Kelola Reseller" lewat HTTP,
 * jalur yang sama dengan CLI `reseller:topup`/`reseller:cascade-revoke`
 * (25-reseller-delegation.md).
 */
class DMarketResellerAdminControllerTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string ADMIN_CERT_ID = 'admin-reseller-http';

    private const int ADMIN_HOLDER_SEED = 60;

    private const string RESELLER_CERT_ID = 'reseller-http-1';

    private const int RESELLER_HOLDER_SEED = 61;

    private const int BASE_QUOTA = 5;

    private const string ADMIN_PASSPHRASE = 'admin-reseller-http-passphrase-2026';

    private const string BASE = '/api/plugins/dmarket-reseller-admin';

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

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);

        $this->ingestAdminCert();
        $this->ingestResellerCert();
        $this->sealAdminEnvelope();
    }

    protected function tearDown(): void
    {
        @unlink(KeyVaultPaths::envelope(self::vaultRole()));
        @unlink(KeyVaultPaths::attempts(self::vaultRole()));

        parent::tearDown();
    }

    private static function vaultRole(): string
    {
        return 'operational-signer/'.self::ADMIN_CERT_ID;
    }

    private function ingestAdminCert(): void
    {
        $cert = $this->operationalCert(
            self::ADMIN_CERT_ID, self::ADMIN_HOLDER_SEED,
            [Capability::ResellerTopup->value, Capability::ResellerRevoke->value, Capability::ResellerRevokeCascade->value],
            self::ROOT_EPOCH, self::ROOT_SEEDS,
        );
        $event = $this->certIssueEvent('ae-'.self::ADMIN_CERT_ID, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->app->make(AuthorityIngestPipeline::class)->ingest($event)->outcome);
    }

    private function ingestResellerCert(): void
    {
        $cert = $this->resellerCert(self::RESELLER_CERT_ID, self::RESELLER_HOLDER_SEED, self::BASE_QUOTA, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-'.self::RESELLER_CERT_ID, 1, null, $cert, CertResolver::TYPE_RESELLER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->app->make(AuthorityIngestPipeline::class)->ingest($event)->outcome);
    }

    /** Envelope admin di-seal deterministik dari seed cert-nya — pubkey wajib cocok holder_pubkey. */
    private function sealAdminEnvelope(): void
    {
        $path = KeyVaultPaths::envelope(self::vaultRole());
        if (is_file($path)) {
            return;
        }

        $adapter = MachineIdResolver::detect();
        $envelope = EnvelopeCodec::seal(
            KeyEnvelope::ROLE_OPERATIONAL_ADMIN, DomainSeparation::NETWORK_ID,
            $this->seedHex(self::ADMIN_HOLDER_SEED), self::ADMIN_PASSPHRASE,
            $adapter->platformNamespace(), $adapter->current(),
        );
        AtomicFile::write($path, $envelope->toJson());
    }

    private function credentials(): array
    {
        return ['cert_id' => self::ADMIN_CERT_ID, 'passphrase' => self::ADMIN_PASSPHRASE];
    }

    public function test_index_menampilkan_reseller_dgn_kuota_efektif(): void
    {
        $response = $this->getJson(self::BASE.'/resellers')->assertOk();

        $row = collect($response->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertNotNull($row);
        $this->assertSame(self::BASE_QUOTA, $row['base_quota']);
        $this->assertSame(self::BASE_QUOTA, $row['effective_quota']);
        $this->assertSame(0, $row['used']);
        $this->assertFalse($row['revoked']);
    }

    public function test_index_tak_memuat_cert_operational(): void
    {
        $certIds = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->pluck('cert_id');

        $this->assertNotContains(self::ADMIN_CERT_ID, $certIds);
    }

    public function test_topup_menaikkan_kuota_efektif(): void
    {
        $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', [
            'additional_quota' => 20,
            'reason_code' => 'prepaid-credit',
            ...$this->credentials(),
        ])->assertCreated();

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertSame(self::BASE_QUOTA + 20, $row['effective_quota']);
        $this->assertCount(1, $row['topups']);
    }

    /**
     * Tanpa `request_id`, `GovernanceIssuanceService` menurunkan idempotency key
     * dari hash argumen TANPA unsur waktu — top-up kedua yang identik hanya
     * mengembalikan event lama. Dikunci di sini supaya perilaku itu disengaja,
     * bukan kejutan.
     */
    public function test_dua_topup_identik_tanpa_request_id_hanya_terbit_sekali(): void
    {
        $body = [
            'additional_quota' => 20,
            'reason_code' => 'prepaid-credit',
            ...$this->credentials(),
        ];

        $first = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', $body)->assertCreated();
        $second = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', $body)->assertCreated();

        $this->assertSame($first->json('event_hash'), $second->json('event_hash'));

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertSame(self::BASE_QUOTA + 20, $row['effective_quota']);
        $this->assertCount(1, $row['topups']);
    }

    /** Dgn idempotency key dari UI, top-up kedua yang memang disengaja tetap terbit. */
    public function test_topup_kedua_dgn_request_id_berbeda_menaikkan_kuota_lagi(): void
    {
        $body = [
            'additional_quota' => 20,
            'reason_code' => 'prepaid-credit',
            ...$this->credentials(),
        ];

        $first = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', [...$body, 'request_id' => 'req-a'])->assertCreated();
        $second = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', [...$body, 'request_id' => 'req-b'])->assertCreated();

        $this->assertNotSame($first->json('event_hash'), $second->json('event_hash'));

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertSame(self::BASE_QUOTA + 40, $row['effective_quota']);
        $this->assertCount(2, $row['topups']);
    }

    /** Retry percobaan yang sama (kunci sama) tetap satu event — inilah gunanya kunci itu. */
    public function test_retry_topup_dgn_request_id_sama_tidak_menggandakan(): void
    {
        $body = [
            'additional_quota' => 20,
            'reason_code' => 'prepaid-credit',
            'request_id' => 'req-retry',
            ...$this->credentials(),
        ];

        $first = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', $body)->assertCreated();
        $second = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', $body)->assertCreated();

        $this->assertSame($first->json('event_hash'), $second->json('event_hash'));

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertSame(self::BASE_QUOTA + 20, $row['effective_quota']);
    }

    public function test_topup_reason_tak_dikenal_ditolak(): void
    {
        $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', [
            'additional_quota' => 5,
            'reason_code' => 'karena-suka',
            ...$this->credentials(),
        ])->assertStatus(422);
    }

    public function test_topup_ke_cert_tak_dikenal_404(): void
    {
        $this->postJson(self::BASE.'/resellers/tidak-ada/topup', [
            'additional_quota' => 5,
            'reason_code' => 'prepaid-credit',
            ...$this->credentials(),
        ])->assertStatus(404);
    }

    public function test_topup_passphrase_salah_ditolak_tanpa_menerbitkan_event(): void
    {
        $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/topup', [
            'additional_quota' => 5,
            'reason_code' => 'prepaid-credit',
            'cert_id' => self::ADMIN_CERT_ID,
            'passphrase' => 'passphrase-yang-salah-sekali',
        ])->assertStatus(422);

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertSame(self::BASE_QUOTA, $row['effective_quota']);
    }

    public function test_cascade_revoke_mode_none_tercatat(): void
    {
        $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/cascade-revoke', [
            'mode' => CascadeRevoke::MODE_NONE,
            'reason_code' => 'key-compromise',
            ...$this->credentials(),
        ])->assertCreated();

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertCount(1, $row['cascade_revocations']);
        $this->assertSame(CascadeRevoke::MODE_NONE, $row['cascade_revocations'][0]['mode']);
    }

    public function test_cascade_revoke_mode_all_ditolak_dan_diarahkan_ke_root_ceremony(): void
    {
        $response = $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/cascade-revoke', [
            'mode' => CascadeRevoke::MODE_ALL,
            'reason_code' => 'fraud-masal',
            ...$this->credentials(),
        ])->assertStatus(409);

        $this->assertStringContainsString('root ceremony', $response->json('message'));

        $row = collect($this->getJson(self::BASE.'/resellers')->json('resellers'))->firstWhere('cert_id', self::RESELLER_CERT_ID);
        $this->assertSame([], $row['cascade_revocations']);
    }

    public function test_cascade_revoke_from_issue_counter_wajib_menyertakan_counter(): void
    {
        $this->postJson(self::BASE.'/resellers/'.self::RESELLER_CERT_ID.'/cascade-revoke', [
            'mode' => CascadeRevoke::MODE_FROM_ISSUE_COUNTER,
            'reason_code' => 'fork',
            ...$this->credentials(),
        ])->assertStatus(422);
    }
}
