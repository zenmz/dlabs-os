<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogVerifier;
use App\Plugins\DMarket\Package\PackageIngestPipeline;
use App\Plugins\DMarket\Package\PackageVerifier;
use App\Plugins\DMarket\Tests\Concerns\BuildsCatalogFixtures;
use App\Support\PinnedBlobRegistry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Byte artifact rilis wajib tetap dipin di daemon, dan sejak katalog/paket pindah
 * ke paket ini core tak lagi memanggil `PackageStore` langsung — ia mengumpulkan
 * lewat `PinnedBlobRegistry` yang diisi provider paket ini.
 *
 * Kelas cacatnya senyap: kalau pendaftaran itu hilang, `p2p:blob-pins:sync` tetap
 * sukses dan tetap melaporkan angka, cuma angkanya nol — dan byte rilis diam-diam
 * habis dimakan kuota/TTL kernel berminggu-minggu kemudian.
 */
class PinnedReleaseArtifactTest extends TestCase
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private string $blobDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->blobDir = sys_get_temp_dir().'/pinned-release-'.uniqid();
        mkdir($this->blobDir, 0755, true);
        config()->set('p2p.blob_dir', $this->blobDir);
    }

    protected function tearDown(): void
    {
        foreach (glob($this->blobDir.'/*') ?: [] as $f) {
            @unlink($f);
        }
        @rmdir($this->blobDir);

        parent::tearDown();
    }

    public function test_paket_ini_mendaftarkan_sumber_blob_ke_registry_core(): void
    {
        $labels = array_keys($this->app->make(PinnedBlobRegistry::class)->sources());

        $this->assertNotEmpty(
            $labels,
            'Provider DMarket tak mendaftarkan sumber blob apa pun — artifact rilis akan berhenti dipin tanpa satu pun error.'
        );
    }

    public function test_artifact_rilis_terverifikasi_ikut_disematkan(): void
    {
        $artifactHash = $this->seedVerifiedRelease();

        Http::fake([
            '*/blobs/pins' => Http::response(['pinned' => []]),
            '*/blobs/*/pin' => Http::response(['ok' => true]),
        ]);

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();

        Http::assertSent(fn ($r) => str_contains($r->url(), "/blobs/{$artifactHash}/pin") && $r->method() === 'PUT');
    }

    /** @return string hash artifact yang byte-nya benar-benar ada di direktori blob */
    private function seedVerifiedRelease(): string
    {
        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $certResolver = $this->certResolver();

        $authority = new AuthorityIngestPipeline($resolver, $certResolver);
        $catalog = new CatalogIngestPipeline(new CatalogVerifier($certResolver, $resolver));
        $packages = new PackageIngestPipeline(new PackageVerifier($certResolver, $resolver));

        $publisher = $this->operationalCert('publisher-1', 10, ['catalog.publish'], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $authority->ingest(
            $this->certIssueEvent('ae-cert-publisher-1', 1, null, $publisher, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS)
        )->outcome);
        $catalog->ingestProduct($this->productDefinition('plugin:foo', 'publisher-1', 10), now: 1400);

        $signer = $this->releaseSignerCert('rsc-1', 30, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $this->assertSame(IngestOutcome::Valid, $authority->ingest(
            $this->certIssueEvent('ae-cert-rsc-1', 1, null, $signer, CertResolver::TYPE_RELEASE_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS)
        )->outcome);

        $release = $this->packageRelease('rel-1', 'plugin:foo', 'rsc-1', 30);
        $result = $packages->ingestRelease($release, now: 1500);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        // Command hanya menyematkan byte yang BENAR-BENAR ada di daemon; tanpa file
        // ini ia menyaringnya keluar dan uji lulus palsu.
        file_put_contents($this->blobDir.'/'.$release->artifactHash, 'artifact');

        return $release->artifactHash;
    }
}
