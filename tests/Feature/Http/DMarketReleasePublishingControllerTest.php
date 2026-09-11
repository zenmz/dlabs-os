<?php

namespace Tests\Feature\Http;

use App\Licensing\Capability;
use App\Licensing\Catalog\CatalogIngestPipeline;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ReleaseSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Package\PackageRelease;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredPackageRelease;
use App\Licensing\Store\Models\StoredPackageWithdrawal;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\Package\ArtifactStore;
use DLabs\DMarketLicensingKit\Package\ReleasePublishService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\UploadedFile;
use Illuminate\Testing\TestResponse;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;
use ZipArchive;

/**
 * Panel Publikasi Release — plugin ini sebelumnya SATU-SATUNYA plugin DMarket
 * tanpa test HTTP sama sekali, padahal ia memegang jalur penandatanganan
 * release dan gerbang batas transfer kernel.
 *
 * Artifact & blob diarahkan ke temp dir per test; envelope release signer
 * di-seal deterministik supaya pubkey-nya cocok `ReleaseSignerCert` fixture.
 */
class DMarketReleasePublishingControllerTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const string BASE = '/api/plugins/dmarket-release-publishing';

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private const string REL_CERT_ID = 'release-signer-http';

    private const int REL_HOLDER_SEED = 80;

    private const string ADMIN_CERT_ID = 'admin-release-http';

    private const int ADMIN_HOLDER_SEED = 81;

    private const string PASSPHRASE = 'release-publishing-http-passphrase-2026';

    private const string PRODUCT_ID = 'plugin:foo';

    private string $tmpDir;

    /** @var string[] cert_id yang envelope-nya dibuat test — dibersihkan di tearDown */
    private array $sealedCerts = [];

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $this->tmpDir = sys_get_temp_dir().'/release-publishing-'.uniqid();
        foreach (['artifacts', 'blobs', 'zips'] as $sub) {
            mkdir("{$this->tmpDir}/{$sub}", 0775, true);
        }
        config([
            'dmarket-licensing-kit.artifacts.path' => "{$this->tmpDir}/artifacts",
            'p2p.blob_dir' => "{$this->tmpDir}/blobs",
        ]);
        // ArtifactStore singleton membaca config saat resolve PERTAMA — tanpa ini
        // ia menunjuk storage sungguhan dan test mengotori data produksi.
        $this->app->forgetInstance(ArtifactStore::class);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        // Artifact yang diterbitkan disematkan supaya housekeeping blob kernel tak menyapunya.
        $p2p->shouldReceive('blobPin')->andReturn(true);
        $this->app->instance(P2pService::class, $p2p);

        $this->sealEnvelope(self::REL_CERT_ID, self::REL_HOLDER_SEED);
    }

    protected function tearDown(): void
    {
        foreach ($this->sealedCerts as $certId) {
            @unlink(KeyVaultPaths::envelope("release-signer/{$certId}"));
            @unlink(KeyVaultPaths::attempts("release-signer/{$certId}"));
        }
        $this->hapusRekursif($this->tmpDir);

        parent::tearDown();
    }

    private function hapusRekursif(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }
        foreach (scandir($dir) as $entry) {
            if ($entry === '.' || $entry === '..') {
                continue;
            }
            $path = "{$dir}/{$entry}";
            is_dir($path) ? $this->hapusRekursif($path) : @unlink($path);
        }
        @rmdir($dir);
    }

    /**
     * Envelope di-seal DETERMINISTIK dari seed (bukan `HotKeyVault::generate()`
     * yang random) — pubkey-nya WAJIB persis sama dengan holder_pubkey cert
     * fixture, kalau tidak release yang ditandatangani gagal verifikasi.
     */
    private function sealEnvelope(string $certId, int $holderSeed): void
    {
        $this->sealedCerts[] = $certId;
        $path = KeyVaultPaths::envelope("release-signer/{$certId}");
        $adapter = MachineIdResolver::detect();
        AtomicFile::write($path, EnvelopeCodec::seal(
            KeyEnvelope::ROLE_RELEASE_SIGNER, DomainSeparation::NETWORK_ID,
            $this->seedHex($holderSeed), self::PASSPHRASE,
            $adapter->platformNamespace(), $adapter->current(),
        )->toJson());
    }

    /**
     * `BuildsLicenseFixtures::releaseSignerCert()` meng-hardcode not_after
     * 999999999 (tahun 2001) — cukup untuk test yang memakai `now` fixture,
     * tapi controller ini memakai `time()` NYATA, jadi certnya harus valid
     * jauh melampaui waktu sungguhan saat test jalan.
     */
    private function ingestReleaseCert(array $productScope = ['*'], string $certId = self::REL_CERT_ID, int $holderSeed = self::REL_HOLDER_SEED, int $sequence = 1, ?string $prevHash = null): void
    {
        $holderPubkey = $this->keypair($holderSeed)['public_hex'];
        $template = new ReleaseSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $productScope, 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new ReleaseSignerCert(
            DomainSeparation::NETWORK_ID, $certId, $holderPubkey, $productScope, 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );

        $event = $this->certIssueEvent("ae-cert-{$certId}", $sequence, $prevHash, $cert, CertResolver::TYPE_RELEASE_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
    }

    /**
     * `PackageIngestPipeline::ingestRelease()` mengharuskan ProductDefinition
     * VALID — tanpa ini release di-quarantine, bukan diterbitkan. Produknya
     * diterbitkan cert operational (admin), bukan release signer.
     */
    private function ingestProduct(string $productId = self::PRODUCT_ID): void
    {
        $prev = StoredAuthorityEvent::query()->where('authority_sequence', 1)->firstOrFail();

        $capabilities = [Capability::CatalogPublish->value];
        $holderPubkey = $this->keypair(self::ADMIN_HOLDER_SEED)['public_hex'];
        $template = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, self::ADMIN_CERT_ID, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH, [],
        );
        $cert = new OperationalSignerCert(
            DomainSeparation::NETWORK_ID, self::ADMIN_CERT_ID, $holderPubkey, $capabilities, ['*'], null, 1000, 99999999999, self::ROOT_EPOCH,
            $this->rootSign(self::ROOT_SEEDS, $template->signingBytes()),
        );
        $event = $this->certIssueEvent('ae-cert-'.self::ADMIN_CERT_ID, 2, $prev->event_hash, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $ingest = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $ingest->outcome, $ingest->reason ?? '');

        $product = $this->productDefinition($productId, self::ADMIN_CERT_ID, self::ADMIN_HOLDER_SEED);
        $this->app->make(CatalogIngestPipeline::class)->ingestProduct($product, now: 1000);
    }

    private function makeZip(string $name, ?array $manifest = ['slug' => 'foo', 'version' => '1.0.0'], string $isi = 'isi'): string
    {
        $path = "{$this->tmpDir}/zips/{$name}.zip";
        $zip = new ZipArchive;
        $zip->open($path, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        if ($manifest !== null) {
            $zip->addFromString('manifest.json', json_encode($manifest));
        }
        $zip->addFromString('isi.txt', $isi);
        $zip->close();

        return $path;
    }

    private function publish(string $zipPath, array $overrides = []): TestResponse
    {
        // `$test = true` supaya `getRealPath()` menunjuk file nyata —
        // `ReleasePublishService` benar-benar membaca byte-nya.
        return $this->post(self::BASE.'/releases', [
            'product_id' => self::PRODUCT_ID,
            'version' => '1.0.0',
            'artifact' => new UploadedFile($zipPath, basename($zipPath), 'application/zip', null, true),
            'artifact_format' => PackageRelease::FORMAT_PLUGIN_ZIP,
            'platform' => 'darwin-arm64',
            'source_protection' => PackageRelease::SOURCE_PROTECTION_NONE,
            'cert_id' => self::REL_CERT_ID,
            'passphrase' => self::PASSPHRASE,
            ...$overrides,
        ]);
    }

    // ---------------------------------------------------------------

    public function test_status_menampilkan_ringkasan_paket_dan_produk_valid(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();

        $this->getJson(self::BASE.'/status')->assertOk()
            ->assertJsonPath('products.0.product_id', self::PRODUCT_ID)
            ->assertJsonStructure(['releases_valid', 'releases_quarantined', 'withdrawals_valid', 'withdrawals_quarantined', 'products']);
    }

    /**
     * Inti pemisahan "release ≠ pengeluaran lisensi": key release signer
     * mendarat di direktori vault SENDIRI, bukan slot operational signer.
     */
    public function test_generate_key_membuat_envelope_release_signer_terpisah(): void
    {
        $certId = 'rel-baru-http';
        $this->sealedCerts[] = $certId;

        $res = $this->postJson(self::BASE.'/keys', ['cert_id' => $certId, 'passphrase' => self::PASSPHRASE])
            ->assertCreated()->json();

        $this->assertSame(64, strlen($res['holder_pubkey']));
        $this->assertFileExists(KeyVaultPaths::envelope("release-signer/{$certId}"));
        $this->assertFileDoesNotExist(KeyVaultPaths::envelope("operational-signer/{$certId}"));
    }

    public function test_generate_key_kedua_kali_konflik_409(): void
    {
        $this->postJson(self::BASE.'/keys', ['cert_id' => self::REL_CERT_ID, 'passphrase' => self::PASSPHRASE])
            ->assertStatus(409);
    }

    public function test_publish_menyimpan_artifact_dan_menyediakan_blob(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();

        $res = $this->publish($this->makeZip('ok'))->assertCreated()->json();

        $this->assertNotEmpty($res['content_hash']);
        $hash = $res['artifact_hash'];

        $this->assertSame(1, StoredPackageRelease::query()->where('verify_status', 'valid')->count());
        $this->assertFileExists("{$this->tmpDir}/artifacts/{$hash}.zip");
        // Byte disediakan SEBELUM broadcast — kalau tidak, ada jendela waktu di
        // mana release terlihat ada tapi tak bisa ditarik siapa pun.
        $this->assertFileExists("{$this->tmpDir}/blobs/{$hash}");
    }

    /**
     * Artifact di atas batas transfer kernel bisa lolos publish tapi ditolak
     * HTTP 400 saat ditarik — kegagalan muncul di pihak yang tak bisa
     * memperbaikinya.
     */
    public function test_publish_menolak_artifact_di_atas_batas_transfer_kernel(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();

        $path = "{$this->tmpDir}/zips/besar.zip";
        $zip = new ZipArchive;
        $zip->open($path, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'version' => '1.0.0']));
        // Entry tak terkompresi seukuran di atas MAX_TRANSFERABLE_BYTES —
        // isinya nol byte berulang, jadi murah dibuat tapi ukurannya nyata.
        $zip->addFromString('besar.bin', str_repeat("\0", ReleasePublishService::MAX_TRANSFERABLE_BYTES + 1024));
        $zip->setCompressionName('besar.bin', ZipArchive::CM_STORE);
        $zip->close();

        $this->assertGreaterThan(ReleasePublishService::MAX_TRANSFERABLE_BYTES, filesize($path));

        $res = $this->publish($path)->assertStatus(422);
        $this->assertStringContainsString('melebihi batas transfer kernel', $res->json('message'));

        // Yang penting bukan cuma "ditolak", tapi "tak sempat tersiar".
        $this->assertSame(0, StoredPackageRelease::query()->count());
        $this->assertSame([], glob("{$this->tmpDir}/blobs/*") ?: []);
    }

    public function test_publish_tanpa_produk_dikenal_di_quarantine_dan_422(): void
    {
        $this->ingestReleaseCert();
        // Sengaja TANPA ingestProduct().

        $this->publish($this->makeZip('tanpa-produk'))->assertStatus(422);

        $row = StoredPackageRelease::query()->first();
        $this->assertNotNull($row, 'quarantine harus dipersist — urutan gossip tak dijamin');
        $this->assertSame('quarantined', $row->verify_status);
    }

    public function test_publish_zip_tanpa_manifest_ditolak(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();

        $this->publish($this->makeZip('tanpa-manifest', manifest: null))->assertStatus(422);

        $this->assertSame(0, StoredPackageRelease::query()->count());
    }

    /** Cert di luar product_scope: invalid, dan invalid TIDAK dipersist (beda dari quarantine). */
    public function test_publish_dengan_cert_di_luar_product_scope_ditolak(): void
    {
        $this->ingestReleaseCert(productScope: ['plugin:lain']);
        $this->ingestProduct();

        $this->publish($this->makeZip('scope'))->assertStatus(422);

        $this->assertSame(0, StoredPackageRelease::query()->where('verify_status', 'valid')->count());
    }

    public function test_publish_passphrase_salah_422(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();

        $this->publish($this->makeZip('salah'), ['passphrase' => 'passphrase-salah-total-2026'])
            ->assertStatus(422);

        $this->assertSame(0, StoredPackageRelease::query()->count());
    }

    /** Content-addressed: byte sama = satu file, walau release_id berbeda. */
    public function test_publish_ulang_byte_sama_idempoten(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();
        $zip = $this->makeZip('idem');

        $this->publish($zip, ['release_id' => 'rel-1'])->assertCreated();
        $this->publish($zip, ['release_id' => 'rel-2', 'version' => '1.0.1'])->assertCreated();

        $this->assertSame(2, StoredPackageRelease::query()->count());
        $this->assertCount(1, glob("{$this->tmpDir}/artifacts/*.zip"));
    }

    public function test_index_menampilkan_release_dan_flag_withdrawn(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();
        $this->publish($this->makeZip('wd'), ['release_id' => 'rel-wd'])->assertCreated();

        $this->getJson(self::BASE.'/releases')->assertOk()->assertJsonPath('releases.0.withdrawn', false);

        $this->postJson(self::BASE.'/releases/rel-wd/withdraw', [
            'reason_code' => 'cacat', 'cert_id' => self::REL_CERT_ID, 'passphrase' => self::PASSPHRASE,
        ])->assertCreated();

        $this->getJson(self::BASE.'/releases')->assertOk()
            ->assertJsonPath('releases.0.withdrawn', true)
            ->assertJsonCount(1, 'withdrawals');
    }

    /**
     * Withdraw untuk release yang belum pernah terlihat di-quarantine, BUKAN
     * ditolak permanen — urutan gossip tak dijamin, release-nya bisa menyusul.
     */
    public function test_withdraw_release_tak_dikenal_di_quarantine_dan_422(): void
    {
        $this->ingestReleaseCert();
        $this->ingestProduct();

        $this->postJson(self::BASE.'/releases/rel-hantu/withdraw', [
            'reason_code' => 'cacat', 'cert_id' => self::REL_CERT_ID, 'passphrase' => self::PASSPHRASE,
        ])->assertStatus(422);

        $row = StoredPackageWithdrawal::query()->first();
        $this->assertNotNull($row);
        $this->assertSame('quarantined', $row->verify_status);
    }
}
