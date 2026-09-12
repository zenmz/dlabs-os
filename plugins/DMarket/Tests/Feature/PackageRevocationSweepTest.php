<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;
use App\Plugins\DMarket\Package\PackageIngestPipeline;
use App\Plugins\DMarket\Package\PackageStore;
use App\Plugins\DMarket\Package\PackageVerifier;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Mirror `Catalog\CatalogRevocationSweepTest` untuk jalur paket rilis: cert
 * release-signer yang dicabut BELAKANGAN harus menutup release yang sudah
 * terlanjur valid, di sisi sapu maupun sisi baca.
 *
 * Bagian terpenting di sini justru yang TIDAK ikut disapu: withdrawal. Lihat
 * `test_withdrawal_tidak_ikut_tersapu_saat_cert_penandatangannya_dicabut`.
 */
class PackageRevocationSweepTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private CatalogIngestPipeline $catalog;

    private PackageIngestPipeline $packages;

    private AuthorityIngestPipeline $authority;

    private PackageStore $store;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $certResolver = $this->certResolver();

        $this->authority = new AuthorityIngestPipeline($resolver, $certResolver);
        $this->catalog = new CatalogIngestPipeline(new CatalogVerifier($certResolver, $resolver));
        $this->packages = new PackageIngestPipeline(new PackageVerifier($certResolver, $resolver));
        $this->store = new PackageStore($this->packages, $certResolver);
    }

    private function ingestCert(string $certId, int $holderSeed, string $certType): void
    {
        $cert = $certType === CertResolver::TYPE_RELEASE_SIGNER
            ? $this->releaseSignerCert($certId, $holderSeed, self::ROOT_EPOCH, self::ROOT_SEEDS)
            : $this->operationalCert($certId, $holderSeed, ['catalog.publish'], self::ROOT_EPOCH, self::ROOT_SEEDS);

        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, $certType, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->authority->ingest($event)->outcome);
    }

    private function revoke(string $certId): void
    {
        $revoke = $this->certRevokeEvent('ae-revoke-'.$certId, $certId, 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->authority->ingest($revoke);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    private function seedProduct(string $productId = 'plugin:foo'): void
    {
        $this->ingestCert('publisher-1', 10, CertResolver::TYPE_OPERATIONAL_SIGNER);
        $result = $this->catalog->ingestProduct($this->productDefinition($productId, 'publisher-1', 10), now: 1400);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    public function test_revoke_cert_release_signer_menghapus_release_yang_sudah_valid(): void
    {
        $this->seedProduct();
        $this->ingestCert('rsc-1', 30, CertResolver::TYPE_RELEASE_SIGNER);

        $release = $this->packageRelease('rel-1', 'plugin:foo', 'rsc-1', 30);
        $this->assertSame(IngestOutcome::Valid, $this->packages->ingestRelease($release, now: 1500)->outcome);
        $this->assertNotNull($this->store->verifiedReleaseById('rel-1'));

        $this->revoke('rsc-1');

        $this->assertNull(StoredPackageRelease::find($release->contentHash()));
        $this->assertNull($this->store->verifiedReleaseById('rel-1'));
        $this->assertSame([], $this->store->releasesForProduct('plugin:foo'));
        $this->assertSame([], $this->store->allVerifiedReleases());
        $this->assertSame([], $this->store->installableReleases('plugin:foo', 'darwin-arm64'));
        $this->assertSame(0, $this->store->statusSummary()['releases_valid']);
    }

    /**
     * Penarikan yang sah TETAP mengikat walau cert penandatangannya dicabut
     * belakangan. Menyapunya akan membuka kembali release yang sudah ditarik —
     * `PackageVerifier::verifyWithdrawal()` tidak mengharuskan withdrawal
     * ditandatangani cert yang sama dengan release-nya, jadi ini bukan kasus
     * teoretis.
     */
    public function test_withdrawal_tidak_ikut_tersapu_saat_cert_penandatangannya_dicabut(): void
    {
        $this->seedProduct();
        $this->ingestCert('rsc-1', 30, CertResolver::TYPE_RELEASE_SIGNER);
        $this->ingestCert('rsc-2', 31, CertResolver::TYPE_RELEASE_SIGNER);

        // Release ditandatangani rsc-1, penarikannya oleh rsc-2 (signer keamanan lain).
        $release = $this->packageRelease('rel-1', 'plugin:foo', 'rsc-1', 30);
        $this->assertSame(IngestOutcome::Valid, $this->packages->ingestRelease($release, now: 1500)->outcome);
        $withdrawal = $this->packageWithdrawal('wd-1', 'rel-1', 'rsc-2', 31);
        $this->assertSame(IngestOutcome::Valid, $this->packages->ingestWithdrawal($withdrawal, now: 1600)->outcome);
        $this->assertSame([], $this->store->installableReleases('plugin:foo', 'darwin-arm64'));

        $this->revoke('rsc-2');

        $this->assertNotNull(StoredPackageWithdrawal::find($withdrawal->contentHash()), 'penarikan tidak boleh hilang saat cert penandatangannya dicabut');
        $this->assertTrue($this->store->isWithdrawn('rel-1'));
        $this->assertSame([], $this->store->installableReleases('plugin:foo', 'darwin-arm64'), 'release yang sudah ditarik tak boleh hidup lagi');
    }

    /** Lapis kedua: baris valid yang luput dari sapu tetap tak keluar dari `verified*()`. */
    public function test_gerbang_baca_menyaring_release_dari_cert_revoked(): void
    {
        $this->seedProduct();
        $this->ingestCert('rsc-1', 30, CertResolver::TYPE_RELEASE_SIGNER);

        $release = $this->packageRelease('rel-1', 'plugin:foo', 'rsc-1', 30);
        $this->assertSame(IngestOutcome::Valid, $this->packages->ingestRelease($release, now: 1500)->outcome);
        $row = StoredPackageRelease::find($release->contentHash())->toArray();

        $this->revoke('rsc-1');
        StoredPackageRelease::query()->create($row);
        $this->assertSame(StoredPackageRelease::VERIFY_VALID, StoredPackageRelease::find($release->contentHash())->verify_status);

        $this->assertNull($this->store->verifiedReleaseById('rel-1'));
        $this->assertNull($this->store->verifiedReleaseByArtifactHash($release->artifactHash));
        $this->assertSame([], $this->store->releasesForProduct('plugin:foo'));
        $this->assertSame([], $this->store->allVerifiedReleases());
        $this->assertSame(0, $this->store->statusSummary()['releases_valid']);
    }
}
