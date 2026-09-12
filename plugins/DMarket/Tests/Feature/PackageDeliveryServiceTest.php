<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Commerce\Order\Models\OrderRecord;
use App\Plugins\DMarket\Package\ArtifactFetcher;
use App\Plugins\DMarket\Package\ArtifactInspector;
use App\Plugins\DMarket\Package\ArtifactVerifier;
use App\Plugins\DMarket\Package\MirrorDirectory;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;
use App\Plugins\DMarket\Package\PackageDelivery;
use App\Plugins\DMarket\Package\PackageDeliveryService;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageStore;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

/**
 * Jalur otomatis "order approved → byte artifact menyusul".
 *
 * Yang dikunci di sini bukan pengambilan byte-nya (itu `ArtifactFetcherTest`),
 * melainkan keputusan di atasnya: release MANA yang dipilih, dari peer mana, dan
 * apa yang tercatat di order — termasuk saat gagal, karena catatan kegagalanlah
 * yang membuat tombol "coba lagi" di UI punya isi.
 */
class PackageDeliveryServiceTest extends TestCase
{
    use RefreshDatabase;

    private string $dir;

    private string $blobDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->dir = sys_get_temp_dir().'/pkg-delivery-'.uniqid();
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

    private function service(): PackageDeliveryService
    {
        $p2p = app(P2pService::class);

        return new PackageDeliveryService(
            app(PackageStore::class),
            new ArtifactFetcher(
                $p2p,
                new ArtifactVerifier(new ArtifactInspector, app(PackageStore::class)),
                new MirrorDirectory($p2p),
            ),
            $p2p,
        );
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

    private function storeRelease(string $zipPath, string $releaseId, string $version, int $issuedAt): PackageRelease
    {
        $facts = (new ArtifactInspector)->inspect($zipPath);

        $release = new PackageRelease(
            networkId: 'dlabsos-production-v1',
            releaseId: $releaseId,
            productId: 'plugin:foo',
            version: $version,
            artifactHash: $facts['artifact_hash'],
            artifactSize: $facts['artifact_size'],
            artifactFormat: PackageRelease::FORMAT_PLUGIN_ZIP,
            platform: PackageRelease::PLATFORM_ANY,
            minKernel: '0.0.0',
            maxKernel: null,
            manifestHash: $facts['manifest_hash'],
            sourceProtection: PackageRelease::SOURCE_PROTECTION_NONE,
            releaseSignerCertId: 'rsc-1',
            issuedAt: $issuedAt,
        );

        StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_VALID)->save();

        return $release;
    }

    private function order(string $orderId = 'ord-1', string $seller = 'peer-penjual'): OrderRecord
    {
        return OrderRecord::create([
            'order_id' => $orderId,
            'role' => 'buyer',
            'status' => 'approved',
            'counterparty_endpoint_id' => $seller,
            'request_json' => ['requested_product_id' => 'plugin:foo'],
        ]);
    }

    public function test_release_terbaru_ditarik_dari_endpoint_penjual_dan_dicatat_di_order(): void
    {
        $lama = $this->makeZip('lama.zip');
        $baru = $this->makeZip('baru.zip');
        file_put_contents($baru, file_get_contents($baru).'x'); // byte beda → hash beda

        $this->storeRelease($lama, 'rel-lama', '1.0.0', 1000);
        $releaseBaru = $this->storeRelease($baru, 'rel-baru', '1.1.0', 2000);

        Http::fake(function ($request) use ($baru, $releaseBaru) {
            if (str_contains($request->url(), '/blobs/pull')) {
                // Kernel yang menaruh byte saat pull sukses — ditiru di sini.
                $this->assertStringContainsString('peer=peer-penjual', urldecode($request->url()));
                copy($baru, $this->blobDir.'/'.$releaseBaru->artifactHash);

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $record = $this->order();
        $result = $this->service()->deliverForOrder($record);

        $this->assertSame(PackageDelivery::STATE_VERIFIED, $result->state);
        $this->assertSame('rel-baru', $result->releaseId, 'release terbaru yang dipilih, bukan yang pertama tersimpan');

        $stored = PackageDelivery::of($record->refresh());
        $this->assertSame(PackageDelivery::STATE_VERIFIED, $stored->state);
        $this->assertSame('peer-penjual', $stored->source);
        $this->assertSame('1.1.0', $stored->version);
    }

    public function test_release_yang_ditarik_penerbit_tidak_pernah_dipilih(): void
    {
        Http::fake(); // tak boleh ada panggilan jaringan sama sekali
        $zip = $this->makeZip('withdrawn.zip');
        $release = $this->storeRelease($zip, 'rel-withdrawn', '1.0.0', 1000);

        StoredPackageWithdrawal::query()->create([
            'content_hash' => str_repeat('a', 64),
            'schema_version' => 1,
            'network_id' => 'dlabsos-production-v1',
            'withdrawal_id' => 'wd-1',
            'release_id' => $release->releaseId,
            'reason_code' => 'security',
            'release_signer_cert_id' => 'rsc-1',
            'issued_at' => 1200,
            'signature' => 'x',
            'verify_status' => StoredPackageWithdrawal::VERIFY_VALID,
        ]);

        $result = $this->service()->deliverForOrder($this->order());

        $this->assertSame(PackageDelivery::STATE_PENDING, $result->state);
        $this->assertStringContainsString('Belum ada release terverifikasi', (string) $result->reason);
        Http::assertNothingSent();
    }

    public function test_belum_ada_release_dicatat_pending_bukan_gagal(): void
    {
        Http::fake();

        $record = $this->order();
        $result = $this->service()->deliverForOrder($record);

        // `pending` PENTING: metadata release menumpang feed katalog dan bisa
        // menyusul kapan saja — memberi vonis `failed` di sini akan membuat UI
        // menampilkan merah untuk keadaan yang sepenuhnya normal.
        $this->assertSame(PackageDelivery::STATE_PENDING, $result->state);
        $this->assertSame(PackageDelivery::STATE_PENDING, PackageDelivery::of($record->refresh())->state);
        Http::assertNothingSent();
    }

    public function test_kegagalan_menarik_dicatat_lengkap_dengan_daftar_sumber_yang_dicoba(): void
    {
        $zip = $this->makeZip('offline.zip');
        $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);

        Http::fake(function ($request) {
            if (str_contains($request->url(), '/blobs/pull')) {
                return Http::response(['error' => 'connect: timed out (15s)'], 502);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $record = $this->order();
        $result = $this->service()->deliverForOrder($record);

        $this->assertSame(PackageDelivery::STATE_FAILED, $result->state);

        $stored = PackageDelivery::of($record->refresh());
        $this->assertSame(PackageDelivery::STATE_FAILED, $stored->state);
        $this->assertStringContainsString('tak terjangkau', implode("\n", $stored->attempts));
    }

    public function test_pengambilan_ulang_tak_menghapus_jejak_asal_usul_byte(): void
    {
        $zip = $this->makeZip('ulang.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);

        Http::fake(function ($request) use ($zip, $release) {
            if (str_contains($request->url(), '/blobs/pull')) {
                copy($zip, $this->blobDir.'/'.$release->artifactHash);

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $record = $this->order();
        $service = $this->service();

        $pertama = $service->deliverForOrder($record);
        $this->assertSame('peer-penjual', $pertama->source);

        // Frame `order-approved` ganda (mailbox at-least-once) → job kedua. Byte
        // sudah ada, jadi hasilnya "lokal" — tapi catatan asal-usul yang benar
        // TIDAK boleh tertimpa olehnya.
        $kedua = $service->deliverForOrder($record->refresh());

        $this->assertSame('peer-penjual', $kedua->source);
        $this->assertSame('peer-penjual', PackageDelivery::of($record->refresh())->source);
    }

    public function test_kegagalan_tak_boleh_menurunkan_catatan_yang_sudah_berhasil(): void
    {
        $zip = $this->makeZip('turun.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);
        copy($zip, $this->blobDir.'/'.$release->artifactHash);

        $record = $this->order();
        $service = $this->service();

        // Tombol "Tarik byte" berhasil duluan.
        Http::fake(fn () => Http::response(['endpoint_id' => 'self-node'], 200));
        $sukses = $service->deliver($release, peers: ['peer-penjual'], record: $record);
        $this->assertSame(PackageDelivery::STATE_VERIFIED, $sukses->state);

        // Job yang start lebih dulu baru selesai SESUDAHNYA, dan gagal. Byte-nya
        // masih ada di disk — layar tak boleh berbalik jadi "byte belum didapat".
        $record->refresh();
        $gagal = new PackageDelivery(
            state: PackageDelivery::STATE_FAILED,
            releaseId: $release->releaseId,
            artifactHash: $release->artifactHash,
            reason: 'peer tak terjangkau',
            updatedAt: time(),
        );
        $gagal->writeTo($record);
        // ^ menulis langsung = keadaan SEBELUM aturan ini ada; sekarang lewat service:
        $service->deliver($release, peers: [], record: $record->refresh());

        $this->assertSame(PackageDelivery::STATE_VERIFIED, PackageDelivery::of($record->refresh())->state);
    }

    public function test_release_yang_belum_mendarat_ditandai_layak_diulang(): void
    {
        Http::fake();

        $pending = $this->service()->deliverForOrder($this->order());

        $this->assertSame(PackageDelivery::STATE_PENDING, $pending->state);
        // Tanpa tanda ini job berhenti pada percobaan pertama, dan byte tak pernah
        // menyusul walau metadata release-nya mendarat semenit kemudian.
        $this->assertTrue($pending->retryable);
    }

    public function test_sumber_tak_terjangkau_ditandai_layak_diulang(): void
    {
        $zip = $this->makeZip('takterjangkau.zip');
        $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);

        Http::fake(function ($request) {
            if (str_contains($request->url(), '/blobs/pull')) {
                return Http::response(['error' => 'connect: timed out (15s)'], 502);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $gagal = $this->service()->deliverForOrder($this->order());

        $this->assertSame(PackageDelivery::STATE_FAILED, $gagal->state);
        $this->assertTrue($gagal->retryable, 'peer tak terjangkau itu transien, bukan vonis');
    }

    public function test_byte_yang_ditolak_verifikasi_tidak_ditandai_layak_diulang(): void
    {
        $zip = $this->makeZip('palsu.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);

        Http::fake(function ($request) use ($release) {
            if (str_contains($request->url(), '/blobs/pull')) {
                // Peer menjawab, tapi byte-nya bukan yang dijanjikan release.
                file_put_contents($this->blobDir.'/'.$release->artifactHash, 'bukan zip yang benar');

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $gagal = $this->service()->deliverForOrder($this->order());

        $this->assertSame(PackageDelivery::STATE_FAILED, $gagal->state);
        // Mengulanginya percuma: sumbernya menjawab, byte-nya memang salah.
        $this->assertFalse($gagal->retryable);
    }

    public function test_catatan_pengiriman_tidak_menimpa_isi_fulfillment_lain(): void
    {
        Http::fake();

        $record = $this->order();
        $record->update(['fulfillment_json' => ['shipping' => ['resi' => 'ABC']]]);

        $this->service()->deliverForOrder($record);

        $fulfillment = (array) $record->refresh()->fulfillment_json;
        $this->assertSame(['resi' => 'ABC'], $fulfillment['shipping'], 'isi milik pihak lain di kolom yang sama harus utuh');
        $this->assertArrayHasKey(PackageDelivery::KEY, $fulfillment);
    }

    /**
     * Tarikan bisa hidup bermenit-menit. Kalau prosesnya mati di tengah jalan,
     * tanpa catatan awal ini order tak meninggalkan jejak APA PUN — layar bilang
     * byte belum pernah diminta, padahal percobaannya sudah terjadi dan gagal.
     */
    public function test_pending_dicatat_sebelum_tarikan_dimulai(): void
    {
        $zip = $this->makeZip('a.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);
        $record = $this->order();
        $tercatat = null;

        // Diintip DARI DALAM tarikan: begitu permintaan pull berjalan, catatannya
        // harus sudah ada di DB.
        Http::fake(function ($request) use ($record, &$tercatat) {
            $tercatat ??= PackageDelivery::of($record->fresh());

            return Http::response(['error' => 'peer tak terjangkau'], 502);
        });

        $this->service()->deliverForOrder($record);

        $this->assertNotNull($tercatat, 'tarikan tak pernah dijalankan — testnya tak menguji apa pun');
        $this->assertSame(PackageDelivery::STATE_PENDING, $tercatat->state);
        $this->assertSame($release->artifactHash, $tercatat->artifactHash);
    }
}
