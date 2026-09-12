<?php

namespace App\Plugins\DMarket\Tests\Feature;

use App\Commerce\Order\OrderTopic;
use App\Events\P2pInboundEvent;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Plugins\DMarket\Jobs\FetchPurchasedArtifactJob;
use App\Plugins\DMarket\Listeners\LicenseOrderMailboxListener;
use App\Plugins\DMarket\Package\ArtifactInspector;
use App\Plugins\DMarket\Package\Models\StoredPackageRelease;
use App\Plugins\DMarket\Package\Models\StoredPackageWithdrawal;
use App\Plugins\DMarket\Package\PackageRelease;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Queue;
use Tests\TestCase;

/**
 * Layar "Paket & Instalasi" buyer + pemicunya.
 *
 * Yang dijaga di sini adalah gerbang-gerbangnya: paket yang byte-nya belum ada
 * atau yang sudah ditarik penerbitnya TIDAK boleh bisa dipasang lewat HTTP,
 * berapa pun kali tombolnya ditekan.
 */
class DMarketPackageControllerTest extends TestCase
{
    use RefreshDatabase;

    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->dir = sys_get_temp_dir().'/pkg-http-'.uniqid();
        mkdir($this->dir.'/blobs', 0755, true);

        config()->set('p2p.blob_dir', $this->dir.'/blobs');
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

    private function storeRelease(string $releaseId = 'rel-1'): PackageRelease
    {
        $path = $this->dir.'/paket.zip';
        $zip = new \ZipArchive;
        $zip->open($path, \ZipArchive::CREATE | \ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo']));
        $zip->close();

        $facts = (new ArtifactInspector)->inspect($path);

        $release = new PackageRelease(
            networkId: 'dlabsos-production-v1',
            releaseId: $releaseId,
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
            issuedAt: 1000,
        );

        StoredPackageRelease::fromPackageRelease($release, StoredPackageRelease::VERIFY_VALID)->save();

        return $release;
    }

    public function test_daftar_paket_berangkat_dari_entitlement_aktif(): void
    {
        $this->storeRelease();
        EntitlementCacheRecord::create([
            'license_id' => 'lic-1',
            'product_id' => 'plugin:foo',
            'node_pubkey' => str_repeat('a', 64),
            'kind' => 'lifetime',
            'state' => 'active',
        ]);
        EntitlementCacheRecord::create([
            'license_id' => 'lic-2',
            'product_id' => 'plugin:kadaluarsa',
            'node_pubkey' => str_repeat('b', 64),
            'kind' => 'subscription',
            'state' => 'expired',
        ]);

        $response = $this->getJson('/api/plugins/dmarket/packages')->assertOk();

        $products = array_column($response->json('packages'), 'product_id');
        $this->assertSame(['plugin:foo'], $products, 'lisensi non-aktif tak memberi hak atas paket');
        $this->assertFalse($response->json('packages.0.byte_ready'));
    }

    public function test_install_ditolak_saat_byte_belum_ada(): void
    {
        $release = $this->storeRelease();

        $this->postJson("/api/plugins/dmarket/packages/{$release->releaseId}/install")
            ->assertStatus(409)
            ->assertJsonPath('message', 'Byte artifact belum ada di node ini — tarik dulu.');
    }

    public function test_install_ditolak_saat_release_sudah_ditarik_penerbit(): void
    {
        $release = $this->storeRelease();

        // Byte-nya SENGAJA disiapkan: yang menolak harus penarikannya, bukan
        // kebetulan byte-nya belum ada.
        copy($this->dir.'/paket.zip', $this->dir.'/blobs/'.$release->artifactHash);

        StoredPackageWithdrawal::query()->create([
            'content_hash' => str_repeat('c', 64),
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

        $this->postJson("/api/plugins/dmarket/packages/{$release->releaseId}/install")
            ->assertStatus(422)
            ->assertJsonPath('message', 'Release ini sudah ditarik penerbitnya — pemasangan baru diblokir.');
    }

    public function test_release_tak_dikenal_menghasilkan_404_bukan_500(): void
    {
        $this->getJson('/api/plugins/dmarket/packages/tak-ada')->assertStatus(404);
        $this->postJson('/api/plugins/dmarket/packages/tak-ada/fetch')->assertStatus(404);
        $this->postJson('/api/plugins/dmarket/packages/tak-ada/install')->assertStatus(404);
    }

    public function test_order_approved_mengantrekan_penarikan_byte(): void
    {
        Queue::fake();

        app(LicenseOrderMailboxListener::class)->handle(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => OrderTopic::APP,
            'msg_type' => OrderTopic::MSG_ORDER_APPROVED,
            'payload' => json_encode(['order_id' => 'ord-9', 'license_id' => 'lic-9', 'license_event_hash' => 'h']),
        ]));

        Queue::assertPushed(FetchPurchasedArtifactJob::class, fn ($job) => $job->orderId === 'ord-9');
    }
}
