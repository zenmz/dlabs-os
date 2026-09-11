<?php

namespace Tests\Feature\Licensing\KeyVault;

use App\Licensing\Capability;
use App\Licensing\DomainSeparation;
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
 * Lokasi key yang dipakai CLI penandatanganan.
 *
 * Sejak penerbitan cert pindah ke antrean UI Ops, key nyata hidup PER-CERT di
 * `keys/operational-signer/{cert_id}.envelope.json`. Default lama
 * `--role=operational-admin` menunjuk envelope datar yang tak pernah dibuat
 * siapa pun, jadi seluruh CLI gagal di instalasi nyata — dengan saran
 * `key:issue` yang malah menyesatkan. Test ini mengunci resolusi barunya.
 */
class CliVaultResolutionTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string ADMIN_CERT_ID = 'admin-cli-vault';

    private const int ADMIN_HOLDER_SEED = 70;

    private const string RESELLER_CERT_ID = 'reseller-cli-vault';

    private const int RESELLER_HOLDER_SEED = 71;

    private const string PASSPHRASE = 'cli-vault-resolution-passphrase-2026';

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
        $this->sealEnvelope(self::perCertRole());
    }

    protected function tearDown(): void
    {
        foreach ([self::perCertRole(), self::flatRole()] as $role) {
            @unlink(KeyVaultPaths::envelope($role));
            @unlink(KeyVaultPaths::attempts($role));
        }

        parent::tearDown();
    }

    private static function perCertRole(): string
    {
        return 'operational-signer/'.self::ADMIN_CERT_ID;
    }

    /** Lokasi lama (datar) — dipakai menguji bahwa `--role` eksplisit tetap dihormati. */
    private static function flatRole(): string
    {
        return 'operational-admin-cli-vault-test';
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
        $cert = $this->resellerCert(self::RESELLER_CERT_ID, self::RESELLER_HOLDER_SEED, 5, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-'.self::RESELLER_CERT_ID, 1, null, $cert, CertResolver::TYPE_RESELLER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->app->make(AuthorityIngestPipeline::class)->ingest($event)->outcome);
    }

    private function sealEnvelope(string $role): void
    {
        $adapter = MachineIdResolver::detect();
        $envelope = EnvelopeCodec::seal(
            KeyEnvelope::ROLE_OPERATIONAL_ADMIN, DomainSeparation::NETWORK_ID,
            $this->seedHex(self::ADMIN_HOLDER_SEED), self::PASSPHRASE,
            $adapter->platformNamespace(), $adapter->current(),
        );
        AtomicFile::write(KeyVaultPaths::envelope($role), $envelope->toJson());
    }

    public function test_cert_id_tanpa_role_menemukan_envelope_per_cert(): void
    {
        $this->artisan('reseller:topup', [
            'reseller-cert-id' => self::RESELLER_CERT_ID,
            'amount' => 10,
            '--reason' => 'prepaid-credit',
            '--cert-id' => self::ADMIN_CERT_ID,
        ])
            ->expectsQuestion('Passphrase key "'.self::perCertRole().'"', self::PASSPHRASE)
            ->assertSuccessful();
    }

    public function test_role_eksplisit_tetap_dihormati(): void
    {
        $this->sealEnvelope(self::flatRole());

        $this->artisan('reseller:topup', [
            'reseller-cert-id' => self::RESELLER_CERT_ID,
            'amount' => 10,
            '--reason' => 'prepaid-credit',
            '--cert-id' => self::ADMIN_CERT_ID,
            '--role' => self::flatRole(),
        ])
            ->expectsQuestion('Passphrase key "'.self::flatRole().'"', self::PASSPHRASE)
            ->assertSuccessful();
    }

    /** Cert-id salah = envelope tak ada: pesannya menunjuk key yang benar-benar dipegang mesin ini, bukan `key:issue`. */
    public function test_cert_id_tanpa_envelope_memberi_petunjuk_key_yang_ada(): void
    {
        $this->artisan('reseller:topup', [
            'reseller-cert-id' => self::RESELLER_CERT_ID,
            'amount' => 10,
            '--reason' => 'prepaid-credit',
            '--cert-id' => 'cert-yang-keynya-tak-ada',
        ])
            ->expectsOutputToContain('tidak ditemukan')
            ->expectsOutputToContain(self::ADMIN_CERT_ID)
            ->assertFailed();
    }
}
