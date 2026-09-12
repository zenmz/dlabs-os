<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Plugins\DMarket\Package\ArtifactFetcher;
use App\Plugins\DMarket\Package\ArtifactInspector;
use App\Plugins\DMarket\Package\ArtifactVerifier;
use App\Plugins\DMarket\Package\MirrorDirectory;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageStore;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

/**
 * `ArtifactFetcher` — sumber byte boleh apa saja, keputusannya harus sama
 * (gate G7b: "P2P/HTTPS/manual mirror menghasilkan decision identik untuk bytes
 * sama"). Daemon di-fake; yang diuji orkestrasinya, bukan kernel-nya.
 */
class ArtifactFetcherTest extends TestCase
{
    use RefreshDatabase;

    private string $dir;

    private string $blobDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->dir = sys_get_temp_dir().'/artifact-fetch-'.uniqid();
        $this->blobDir = $this->dir.'/blobs';
        mkdir($this->blobDir, 0755, true);

        config()->set('p2p.blob_dir', $this->blobDir);
        config()->set('workspace.kernel_version', '1.0.0');
    }

    protected function tearDown(): void
    {
        foreach (glob($this->dir.'/{,*/}*', GLOB_BRACE) ?: [] as $f) {
            is_dir($f) ? @rmdir($f) : @unlink($f);
        }
        @rmdir($this->dir);

        parent::tearDown();
    }

    private function makeZip(string $name): string
    {
        $path = $this->dir.'/'.$name;
        $zip = new \ZipArchive;
        $zip->open($path, \ZipArchive::CREATE | \ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo']));
        $zip->close();

        return $path;
    }

    private function releaseFor(string $zipPath): PackageRelease
    {
        $facts = (new ArtifactInspector)->inspect($zipPath);

        return new PackageRelease(
            networkId: 'dlabsos-production-v1',
            releaseId: 'rel-1',
            productId: 'plugin:foo',
            version: '1.0.0',
            artifactHash: $facts['artifact_hash'],
            artifactSize: $facts['artifact_size'],
            artifactFormat: PackageRelease::FORMAT_PLUGIN_ZIP,
            platform: PackageRelease::PLATFORM_ANY,
            minKernel: '0.0.0',
            maxKernel: null,
            manifestHash: $facts['manifest_hash'],
            sourceProtection: PackageRelease::SOURCE_PROTECTION_NONE,
            releaseSignerCertId: 'rsc-1',
            issuedAt: 1500,
        );
    }

    private function fetcher(): ArtifactFetcher
    {
        $p2p = app(P2pService::class);

        return new ArtifactFetcher(
            $p2p,
            new ArtifactVerifier(new ArtifactInspector, app(PackageStore::class)),
            new MirrorDirectory($p2p),
        );
    }

    public function test_byte_yang_sudah_ada_lokal_dipakai_tanpa_menyentuh_jaringan(): void
    {
        Http::fake(); // panggilan apa pun ke daemon = kegagalan test ini
        $zip = $this->makeZip('local.zip');
        $release = $this->releaseFor($zip);
        copy($zip, $this->blobDir.'/'.$release->artifactHash);

        $result = $this->fetcher()->fetch($release);

        $this->assertTrue($result->ok);
        $this->assertSame('lokal', $result->source);
        Http::assertNothingSent();
    }

    public function test_menarik_dari_peer_lalu_memverifikasi(): void
    {
        $zip = $this->makeZip('pull.zip');
        $release = $this->releaseFor($zip);

        // Kernel yang menaruh byte di blob store saat pull berhasil — ditiru di sini.
        Http::fake(function ($request) use ($zip, $release) {
            if (str_contains($request->url(), '/blobs/pull')) {
                copy($zip, $this->blobDir.'/'.$release->artifactHash);

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $result = $this->fetcher()->fetch($release, ['peer-penjual']);

        $this->assertTrue($result->ok, (string) $result->reason);
        $this->assertSame('peer-penjual', $result->source);
    }

    public function test_peer_tak_punya_byte_dilanjutkan_ke_kandidat_berikutnya(): void
    {
        $zip = $this->makeZip('fallback.zip');
        $release = $this->releaseFor($zip);

        Http::fake(function ($request) use ($zip, $release) {
            if (str_contains($request->url(), '/blobs/pull')) {
                if (str_contains($request->url(), 'peer-kosong')) {
                    return Http::response(['ok' => false], 404);
                }
                copy($zip, $this->blobDir.'/'.$release->artifactHash);

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $result = $this->fetcher()->fetch($release, ['peer-kosong', 'peer-punya']);

        $this->assertTrue($result->ok, (string) $result->reason);
        $this->assertSame('peer-punya', $result->source);
        $this->assertStringContainsString('tak punya byte', implode("\n", $result->attempts));
    }

    public function test_peer_tak_terjangkau_dicatat_beda_dari_tak_punya_byte(): void
    {
        $zip = $this->makeZip('offline.zip');
        $release = $this->releaseFor($zip);

        Http::fake(function ($request) {
            if (str_contains($request->url(), '/blobs/pull')) {
                return Http::response(['error' => 'connect: timeout'], 502);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $result = $this->fetcher()->fetch($release, ['peer-offline']);

        $this->assertFalse($result->ok);
        $this->assertStringContainsString('tak terjangkau', implode("\n", $result->attempts));
    }

    public function test_file_manual_diverifikasi_dan_kegagalannya_tidak_disembunyikan(): void
    {
        Http::fake();
        $zip = $this->makeZip('manual.zip');
        $release = $this->releaseFor($zip);

        // Sumber manual yang benar → diterima, hasilnya identik dgn jalur P2P.
        $this->assertTrue($this->fetcher()->fetch($release, [], $zip)->ok);

        // Sumber manual yang salah → BERHENTI, bukan diam-diam beralih ke jaringan.
        $lain = $this->dir.'/lain.zip';
        file_put_contents($lain, 'bukan artifact yang dimaksud');
        $result = $this->fetcher()->fetch($release, ['peer-punya'], $lain);

        $this->assertFalse($result->ok);
        $this->assertStringContainsString('File yang diberikan', $result->reason);
        Http::assertNothingSent();
    }

    public function test_tanpa_sumber_sama_sekali_gagal_dengan_pesan_yang_menjelaskan(): void
    {
        Http::fake(fn () => Http::response(['entries' => []], 200));
        $release = $this->releaseFor($this->makeZip('kosong.zip'));

        $result = $this->fetcher()->fetch($release);

        $this->assertFalse($result->ok);
        $this->assertStringContainsString('Tak ada sumber', $result->reason);
    }
}
