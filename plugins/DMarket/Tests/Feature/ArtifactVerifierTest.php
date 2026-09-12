<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Plugins\DMarket\Package\ArtifactInspector;
use App\Plugins\DMarket\Package\ArtifactVerifier;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;
use App\Plugins\DMarket\Package\PackagePlatform;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageStore;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * `ArtifactVerifier` — lapisan yang memutuskan apakah BYTE yang mendarat benar-benar
 * byte yang dijanjikan `PackageRelease` (gate G7b: "modified ZIP/manifest/hash/
 * signature/platform/compat mismatch ditolak").
 *
 * Zip fixture dibuat di dalam test, bukan disimpan sebagai artefak biner di repo —
 * hash-nya harus dihitung dari byte yang benar-benar ada, dan artefak biner yang
 * di-commit cepat basi tanpa ada yang menyadari.
 */
class ArtifactVerifierTest extends TestCase
{
    use RefreshDatabase;

    private string $dir;

    private ArtifactVerifier $verifier;

    protected function setUp(): void
    {
        parent::setUp();

        $this->dir = sys_get_temp_dir().'/artifact-verifier-'.uniqid();
        mkdir($this->dir, 0755, true);

        $this->verifier = new ArtifactVerifier(new ArtifactInspector, app(PackageStore::class));
    }

    protected function tearDown(): void
    {
        foreach (glob($this->dir.'/*') ?: [] as $f) {
            unlink($f);
        }
        @rmdir($this->dir);

        parent::tearDown();
    }

    /** @param array<string, string> $extra file tambahan di dalam zip */
    private function makeZip(string $name, array $manifest, array $extra = []): string
    {
        $path = $this->dir.'/'.$name;
        $zip = new \ZipArchive;
        $zip->open($path, \ZipArchive::CREATE | \ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode($manifest));
        foreach ($extra as $entry => $content) {
            $zip->addFromString($entry, $content);
        }
        $zip->close();

        return $path;
    }

    private function releaseFor(string $zipPath, array $overrides = []): PackageRelease
    {
        $facts = (new ArtifactInspector)->inspect($zipPath);

        return new PackageRelease(
            networkId: 'dlabsos-production-v1',
            releaseId: $overrides['release_id'] ?? 'rel-1',
            productId: $overrides['product_id'] ?? 'plugin:foo',
            version: '1.0.0',
            artifactHash: $overrides['artifact_hash'] ?? $facts['artifact_hash'],
            artifactSize: $overrides['artifact_size'] ?? $facts['artifact_size'],
            artifactFormat: $overrides['artifact_format'] ?? PackageRelease::FORMAT_PLUGIN_ZIP,
            platform: $overrides['platform'] ?? PackageRelease::PLATFORM_ANY,
            minKernel: $overrides['min_kernel'] ?? '0.0.0',
            maxKernel: $overrides['max_kernel'] ?? null,
            manifestHash: $overrides['manifest_hash'] ?? $facts['manifest_hash'],
            sourceProtection: PackageRelease::SOURCE_PROTECTION_NONE,
            releaseSignerCertId: 'rsc-1',
            issuedAt: 1500,
        );
    }

    private function verify(PackageRelease $release, string $zipPath, ?string $kernel = null)
    {
        return $this->verifier->verify($release, $zipPath, PackagePlatform::current(), $kernel ?? '1.0.0');
    }

    public function test_byte_yang_cocok_diterima(): void
    {
        $zip = $this->makeZip('ok.zip', ['slug' => 'foo', 'name' => 'Foo']);

        $this->assertTrue($this->verify($this->releaseFor($zip), $zip)->valid);
    }

    public function test_byte_diubah_satu_bit_ditolak(): void
    {
        $zip = $this->makeZip('tamper.zip', ['slug' => 'foo']);
        $release = $this->releaseFor($zip);

        // Ganti isi zip SETELAH release ditandatangani — persis skenario mirror nakal.
        $tampered = $this->makeZip('tamper.zip', ['slug' => 'foo'], ['extra.txt' => 'payload tambahan']);

        $result = $this->verify($release, $tampered);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('sha256', $result->reason);
    }

    public function test_manifest_ditukar_ditolak_walau_hash_zip_diklaim_cocok(): void
    {
        $zip = $this->makeZip('manifest-swap.zip', ['slug' => 'foo']);
        // artifact_hash sengaja dibuat cocok dgn byte, tapi manifest_hash dari paket lain.
        $release = $this->releaseFor($zip, ['manifest_hash' => str_repeat('cd', 32)]);

        $result = $this->verify($release, $zip);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('manifest_hash', $result->reason);
    }

    public function test_product_id_manifest_tak_cocok_release_ditolak(): void
    {
        $zip = $this->makeZip('wrong-product.zip', ['slug' => 'bar']);
        $release = $this->releaseFor($zip, ['product_id' => 'plugin:foo']);

        $result = $this->verify($release, $zip);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('product_id', $result->reason);
    }

    public function test_ukuran_tak_cocok_ditolak(): void
    {
        $zip = $this->makeZip('size.zip', ['slug' => 'foo']);
        $release = $this->releaseFor($zip, ['artifact_size' => 999999]);

        $this->assertStringContainsString('Ukuran', (string) $this->verify($release, $zip)->reason);
    }

    public function test_platform_lain_ditolak(): void
    {
        $zip = $this->makeZip('platform.zip', ['slug' => 'foo']);
        $other = PackagePlatform::current() === PackagePlatform::LINUX ? PackagePlatform::WINDOWS : PackagePlatform::LINUX;
        $release = $this->releaseFor($zip, ['platform' => $other]);

        $this->assertStringContainsString('platform', (string) $this->verify($release, $zip)->reason);
    }

    public function test_kernel_di_luar_rentang_ditolak_dua_arah(): void
    {
        $zip = $this->makeZip('kernel.zip', ['slug' => 'foo']);

        $tooOld = $this->verify($this->releaseFor($zip, ['min_kernel' => '2.0.0']), $zip, '1.0.0');
        $this->assertStringContainsString('>= 2.0.0', (string) $tooOld->reason);

        $tooNew = $this->verify($this->releaseFor($zip, ['max_kernel' => '0.9.0']), $zip, '1.0.0');
        $this->assertStringContainsString('<= 0.9.0', (string) $tooNew->reason);
    }

    public function test_release_yang_ditarik_diblokir(): void
    {
        $zip = $this->makeZip('withdrawn.zip', ['slug' => 'foo']);
        $release = $this->releaseFor($zip, ['release_id' => 'rel-withdrawn']);

        StoredPackageWithdrawal::query()->create([
            'network_id' => 'dlabsos-production-v1',
            'withdrawal_id' => 'wd-1',
            'release_id' => 'rel-withdrawn',
            'content_hash' => str_repeat('ef', 32),
            'reason_code' => 'security',
            'issued_at' => 1600,
            'release_signer_cert_id' => 'rsc-1',
            'schema_version' => 1,
            'signature' => str_repeat('00', 64),
            'verify_status' => StoredPackageWithdrawal::VERIFY_VALID,
        ]);

        $result = $this->verify($release, $zip);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('ditarik', $result->reason);
    }

    public function test_file_yang_bukan_paket_dlabsos_ditolak_bukan_meledak(): void
    {
        $zip = $this->makeZip('no-manifest.zip', ['slug' => 'foo']);
        $release = $this->releaseFor($zip);

        $bogus = $this->dir.'/bukan.zip';
        file_put_contents($bogus, 'ini bukan zip');

        $result = $this->verify($release, $bogus);

        $this->assertFalse($result->valid);
        $this->assertStringContainsString('tak terbaca', $result->reason);
    }
}
