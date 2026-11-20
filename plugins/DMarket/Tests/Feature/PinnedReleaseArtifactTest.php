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

/** Release artifact bytes must stay pinned in the daemon via `PinnedBlobRegistry`; a missing registration would silently report zero pins. */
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

    public function test_this_package_registers_its_blob_source_with_the_core_registry(): void
    {
        $labels = array_keys($this->app->make(PinnedBlobRegistry::class)->sources());

        $this->assertNotEmpty(
            $labels,
            'The DMarket provider registered no blob source — release artifacts would stop being pinned without any error.'
        );
    }

    public function test_verified_release_artifact_is_pinned_too(): void
    {
        $artifactHash = $this->seedVerifiedRelease();

        Http::fake([
            '*/blobs/pins' => Http::response(['pinned' => []]),
            '*/blobs/*/pin' => Http::response(['ok' => true]),
        ]);

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();

        Http::assertSent(fn ($r) => str_contains($r->url(), "/blobs/{$artifactHash}/pin") && $r->method() === 'PUT');
    }

    /** @return string artifact hash whose bytes really exist in the blob dir */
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

        // The command only pins bytes that REALLY exist in the daemon; without this file it filters them out and the test passes falsely.
        file_put_contents($this->blobDir.'/'.$release->artifactHash, 'artifact');

        return $release->artifactHash;
    }
}
