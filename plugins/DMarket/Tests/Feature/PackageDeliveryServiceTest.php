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

/** Automatic "order approved -> artifact bytes follow" path: which release is chosen, from which peer, and what is recorded on the order (failures too, so the UI retry button has content). */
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

    public function test_latest_release_is_pulled_from_seller_endpoint_and_recorded_on_order(): void
    {
        $lama = $this->makeZip('lama.zip');
        $baru = $this->makeZip('baru.zip');
        file_put_contents($baru, file_get_contents($baru).'x'); // different bytes -> different hash

        $this->storeRelease($lama, 'rel-lama', '1.0.0', 1000);
        $releaseBaru = $this->storeRelease($baru, 'rel-baru', '1.1.0', 2000);

        Http::fake(function ($request) use ($baru, $releaseBaru) {
            if (str_contains($request->url(), '/blobs/pull')) {
                // The kernel puts bytes down on a successful pull; mimicked here.
                $this->assertStringContainsString('peer=peer-penjual', urldecode($request->url()));
                copy($baru, $this->blobDir.'/'.$releaseBaru->artifactHash);

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $record = $this->order();
        $result = $this->service()->deliverForOrder($record);

        $this->assertSame(PackageDelivery::STATE_VERIFIED, $result->state);
        $this->assertSame('rel-baru', $result->releaseId, 'the newest release is chosen, not the first stored');

        $stored = PackageDelivery::of($record->refresh());
        $this->assertSame(PackageDelivery::STATE_VERIFIED, $stored->state);
        $this->assertSame('peer-penjual', $stored->source);
        $this->assertSame('1.1.0', $stored->version);
    }

    public function test_release_withdrawn_by_publisher_is_never_chosen(): void
    {
        Http::fake(); // no network call allowed at all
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
        $this->assertStringContainsString('No verified release', (string) $result->reason);
        Http::assertNothingSent();
    }

    public function test_no_release_yet_is_recorded_pending_not_failed(): void
    {
        Http::fake();

        $record = $this->order();
        $result = $this->service()->deliverForOrder($record);

        // `pending`, not `failed`: release metadata rides the catalog feed and may arrive any time.
        $this->assertSame(PackageDelivery::STATE_PENDING, $result->state);
        $this->assertSame(PackageDelivery::STATE_PENDING, PackageDelivery::of($record->refresh())->state);
        Http::assertNothingSent();
    }

    public function test_pull_failure_is_recorded_with_the_list_of_tried_sources(): void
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
        $this->assertStringContainsString('unreachable', implode("\n", $stored->attempts));
    }

    public function test_refetch_does_not_erase_the_byte_provenance_trail(): void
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

        // A duplicate `order-approved` frame (at-least-once mailbox) runs a second job; bytes exist so it reports "local", but the real provenance must not be overwritten.
        $kedua = $service->deliverForOrder($record->refresh());

        $this->assertSame('peer-penjual', $kedua->source);
        $this->assertSame('peer-penjual', PackageDelivery::of($record->refresh())->source);
    }

    public function test_failure_must_not_downgrade_an_already_successful_record(): void
    {
        $zip = $this->makeZip('turun.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);
        copy($zip, $this->blobDir.'/'.$release->artifactHash);

        $record = $this->order();
        $service = $this->service();

        // The "pull bytes" button succeeds first.
        Http::fake(fn () => Http::response(['endpoint_id' => 'self-node'], 200));
        $sukses = $service->deliver($release, peers: ['peer-penjual'], record: $record);
        $this->assertSame(PackageDelivery::STATE_VERIFIED, $sukses->state);

        // An earlier-started job finishes AFTER it and fails; the bytes are still on disk, so the screen must not flip back.
        $record->refresh();
        $gagal = new PackageDelivery(
            state: PackageDelivery::STATE_FAILED,
            releaseId: $release->releaseId,
            artifactHash: $release->artifactHash,
            reason: 'peer tak terjangkau',
            updatedAt: time(),
        );
        $gagal->writeTo($record);
        // Writing directly simulates the state before this rule existed; now it goes through the service.
        $service->deliver($release, peers: [], record: $record->refresh());

        $this->assertSame(PackageDelivery::STATE_VERIFIED, PackageDelivery::of($record->refresh())->state);
    }

    public function test_release_not_yet_landed_is_marked_retryable(): void
    {
        Http::fake();

        $pending = $this->service()->deliverForOrder($this->order());

        $this->assertSame(PackageDelivery::STATE_PENDING, $pending->state);
        // Without this flag the job stops after the first attempt and bytes never follow.
        $this->assertTrue($pending->retryable);
    }

    public function test_unreachable_source_is_marked_retryable(): void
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
        $this->assertTrue($gagal->retryable, 'an unreachable peer is transient, not a verdict');
    }

    public function test_bytes_rejected_by_verification_are_not_marked_retryable(): void
    {
        $zip = $this->makeZip('palsu.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);

        Http::fake(function ($request) use ($release) {
            if (str_contains($request->url(), '/blobs/pull')) {
                // The peer answers, but the bytes are not what the release promised.
                file_put_contents($this->blobDir.'/'.$release->artifactHash, 'bukan zip yang benar');

                return Http::response(['ok' => true], 200);
            }

            return Http::response(['endpoint_id' => 'self-node'], 200);
        });

        $gagal = $this->service()->deliverForOrder($this->order());

        $this->assertSame(PackageDelivery::STATE_FAILED, $gagal->state);
        // Retrying is pointless: the source answered and the bytes are wrong.
        $this->assertFalse($gagal->retryable);
    }

    public function test_delivery_record_does_not_overwrite_other_fulfillment_content(): void
    {
        Http::fake();

        $record = $this->order();
        $record->update(['fulfillment_json' => ['shipping' => ['resi' => 'ABC']]]);

        $this->service()->deliverForOrder($record);

        $fulfillment = (array) $record->refresh()->fulfillment_json;
        $this->assertSame(['resi' => 'ABC'], $fulfillment['shipping'], 'content owned by others in the same column must stay intact');
        $this->assertArrayHasKey(PackageDelivery::KEY, $fulfillment);
    }

    // A pull can last minutes; without this initial record a crashed process leaves no trace on the order.
    public function test_pending_is_recorded_before_the_pull_starts(): void
    {
        $zip = $this->makeZip('a.zip');
        $release = $this->storeRelease($zip, 'rel-1', '1.0.0', 1000);
        $record = $this->order();
        $tercatat = null;

        // Peeked from INSIDE the pull: once the pull request runs, the record must already be in the DB.
        Http::fake(function ($request) use ($record, &$tercatat) {
            $tercatat ??= PackageDelivery::of($record->fresh());

            return Http::response(['error' => 'peer tak terjangkau'], 502);
        });

        $this->service()->deliverForOrder($record);

        $this->assertNotNull($tercatat, 'the pull never ran — the test checks nothing');
        $this->assertSame(PackageDelivery::STATE_PENDING, $tercatat->state);
        $this->assertSame($release->artifactHash, $tercatat->artifactHash);
    }
}
