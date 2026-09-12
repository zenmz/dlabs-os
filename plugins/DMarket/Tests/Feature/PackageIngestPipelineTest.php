<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Canonical;
use App\Licensing\Capability;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\PackageIngestPipeline;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageStore;
use App\Plugins\DMarket\Package\PackageVerifier;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * `PackageIngestPipeline` + `PackageVerifier` (40-package-delivery.md) —
 * release publisher-signed hanya sah dari `ReleaseSignerCert`, di-quarantine
 * (bukan ditolak) selama cert/produk rujukan belum tiba, dan penarikan
 * berjalan append-only tanpa mengubah baris release.
 */
class PackageIngestPipelineTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private PackageIngestPipeline $packages;

    private CatalogIngestPipeline $catalog;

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

    private function ingestCert(string $certId, int $holderSeed, string $certType, array $productScope = ['*']): void
    {
        $cert = match ($certType) {
            CertResolver::TYPE_RELEASE_SIGNER => $this->releaseSignerCert($certId, $holderSeed, self::ROOT_EPOCH, self::ROOT_SEEDS, $productScope),
            default => $this->operationalCert($certId, $holderSeed, [Capability::CatalogPublish->value], self::ROOT_EPOCH, self::ROOT_SEEDS),
        };

        // Tiap cert-issue dibuat sebagai genesis (sequence 1, prev null) — pola
        // sama CatalogIngestPipelineTest; test ini tidak menguji kontinuitas chain.
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, $certType, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->authority->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    private function ingestProduct(string $productId = 'plugin:foo'): void
    {
        $this->ingestCert('publisher-1', 10, CertResolver::TYPE_OPERATIONAL_SIGNER);
        $product = $this->catalog->ingestProduct($this->productDefinition($productId, 'publisher-1', 10), now: 1400);
        $this->assertSame(IngestOutcome::Valid, $product->outcome, $product->reason ?? '');
    }

    public function test_release_valid_tersimpan_dan_terbaca_store(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-1', 30, CertResolver::TYPE_RELEASE_SIGNER);

        $release = $this->packageRelease('rel-1', 'plugin:foo', 'rsc-1', 30);
        $result = $this->packages->ingestRelease($release, now: 1500);

        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
        $this->assertSame(StoredPackageRelease::VERIFY_VALID, StoredPackageRelease::find($release->contentHash())->verify_status);
        $this->assertNotNull($this->store->verifiedReleaseById('rel-1'));
        $this->assertCount(1, $this->store->installableReleases('plugin:foo', 'darwin-arm64'));
    }

    public function test_release_tanpa_cert_di_quarantine_lalu_sembuh_saat_cert_tiba(): void
    {
        $this->ingestProduct();

        $release = $this->packageRelease('rel-2', 'plugin:foo', 'rsc-2', 31);
        $result = $this->packages->ingestRelease($release, now: 1500);

        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $this->assertNull($this->store->verifiedReleaseById('rel-2'));

        $this->ingestCert('rsc-2', 31, CertResolver::TYPE_RELEASE_SIGNER);
        $this->packages->reprocessQuarantine(now: 1600);

        $this->assertNotNull($this->store->verifiedReleaseById('rel-2'));
    }

    public function test_release_tanpa_produk_katalog_di_quarantine(): void
    {
        $this->ingestCert('rsc-3', 32, CertResolver::TYPE_RELEASE_SIGNER);

        $result = $this->packages->ingestRelease($this->packageRelease('rel-3', 'plugin:belum-ada', 'rsc-3', 32), now: 1500);

        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $this->assertStringContainsString('product:plugin:belum-ada', $result->reason);
    }

    public function test_release_ditandatangani_cert_operational_ditolak(): void
    {
        $this->ingestProduct();

        // Cert operational (punya catalog.publish) — TIDAK boleh bisa menandatangani release.
        $release = $this->packageRelease('rel-4', 'plugin:foo', 'publisher-1', 10);
        $result = $this->packages->ingestRelease($release, now: 1500);

        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);
        $this->assertStringContainsString('cert:publisher-1', $result->reason);
    }

    public function test_release_signature_palsu_ditolak_permanen(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-5', 33, CertResolver::TYPE_RELEASE_SIGNER);

        // Ditandatangani seed lain (bukan holder cert).
        $release = $this->packageRelease('rel-5', 'plugin:foo', 'rsc-5', 99);
        $result = $this->packages->ingestRelease($release, now: 1500);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertSame(0, StoredPackageRelease::query()->count());
    }

    public function test_release_di_luar_product_scope_cert_ditolak(): void
    {
        $this->ingestProduct('plugin:foo');
        $this->ingestCert('rsc-6', 34, CertResolver::TYPE_RELEASE_SIGNER, ['plugin:lain']);

        $result = $this->packages->ingestRelease($this->packageRelease('rel-6', 'plugin:foo', 'rsc-6', 34), now: 1500);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('product_scope', $result->reason);
    }

    public function test_cert_revoked_membuat_release_baru_ditolak(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-7', 35, CertResolver::TYPE_RELEASE_SIGNER);

        $revoke = $this->certRevokeEvent('ae-revoke-1', 'rsc-7', 1, null, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $this->authority->ingest($revoke)->outcome);

        $result = $this->packages->ingestRelease($this->packageRelease('rel-7', 'plugin:foo', 'rsc-7', 35), now: 1500);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('revoked', $result->reason);
    }

    public function test_withdrawal_memblok_install_tanpa_menghapus_release(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-8', 36, CertResolver::TYPE_RELEASE_SIGNER);
        $release = $this->packageRelease('rel-8', 'plugin:foo', 'rsc-8', 36);
        $this->packages->ingestRelease($release, now: 1500);

        $result = $this->packages->ingestWithdrawal($this->packageWithdrawal('wd-1', 'rel-8', 'rsc-8', 36), now: 1600);

        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
        $this->assertTrue($this->store->isWithdrawn('rel-8'));
        // Release-nya sendiri TIDAK dihapus/diubah — cuma install baru yang diblok.
        $this->assertNotNull($this->store->verifiedReleaseById('rel-8'));
        $this->assertSame([], $this->store->installableReleases('plugin:foo', 'any'));
    }

    public function test_withdrawal_dari_cert_produk_lain_ditolak(): void
    {
        $this->ingestProduct('plugin:foo');
        $this->ingestCert('rsc-9', 37, CertResolver::TYPE_RELEASE_SIGNER);
        $this->packages->ingestRelease($this->packageRelease('rel-9', 'plugin:foo', 'rsc-9', 37), now: 1500);

        // Cert lain yang scope-nya TIDAK mencakup plugin:foo tak boleh menarik release itu.
        $this->ingestCert('rsc-10', 38, CertResolver::TYPE_RELEASE_SIGNER, ['plugin:lain']);
        $result = $this->packages->ingestWithdrawal($this->packageWithdrawal('wd-2', 'rel-9', 'rsc-10', 38), now: 1600);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertFalse($this->store->isWithdrawn('rel-9'));
    }

    public function test_release_platform_tak_cocok_tak_masuk_installable(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-11', 39, CertResolver::TYPE_RELEASE_SIGNER);
        $this->packages->ingestRelease(
            $this->packageRelease('rel-11', 'plugin:foo', 'rsc-11', 39, platform: 'linux-x64'),
            now: 1500,
        );

        $this->assertSame([], $this->store->installableReleases('plugin:foo', 'darwin-arm64'));
        $this->assertCount(1, $this->store->installableReleases('plugin:foo', 'linux-x64'));
    }

    public function test_release_duplikat_terdeteksi_idempoten(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-12', 40, CertResolver::TYPE_RELEASE_SIGNER);
        $release = $this->packageRelease('rel-12', 'plugin:foo', 'rsc-12', 40);

        $this->packages->ingestRelease($release, now: 1500);
        $second = $this->packages->ingestRelease($release, now: 1500);

        $this->assertSame(IngestOutcome::Duplicate, $second->outcome);
        $this->assertSame(1, StoredPackageRelease::query()->count());
    }

    public function test_artifact_format_tak_dikenal_ditolak(): void
    {
        $this->ingestProduct();
        $this->ingestCert('rsc-13', 41, CertResolver::TYPE_RELEASE_SIGNER);

        $unsigned = new PackageRelease(
            'dlabsos-production-v1', 'rel-13', 'plugin:foo', '1.0.0',
            str_repeat('ab', 32), 4096, 'tarball-aneh', PackageRelease::PLATFORM_ANY,
            '0.0.0', null, str_repeat('cd', 32), PackageRelease::SOURCE_PROTECTION_NONE,
            'rsc-13', 1500,
        );
        $release = $unsigned->withSignature(Canonical::sign($unsigned->signingBytes(), $this->seedHex(41)));

        $result = $this->packages->ingestRelease($release, now: 1500);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('artifact_format', $result->reason);
    }
}
