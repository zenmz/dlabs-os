<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Models\PackageJob;
use App\Plugins\DChat\Support\DChatException;
use App\Plugins\DChat\Support\DChatMailbox;
use App\Plugins\DChat\Support\PackageCatalog;
use App\Plugins\DChat\Support\PackagePush;
use App\Plugins\DChat\Support\PushedBlobs;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

/** SENDER side: bytes must not move before the offer is accepted. */
class PackageOfferTest extends TestCase
{
    use RefreshDatabase;

    private const PEER = 'd5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c';

    private const ASING = '00efff8fa6d092cc0cb9a2d6d066f1083549f115c429362cf0c3bfd518c4788e';

    private string $offersDir = '';

    protected function setUp(): void
    {
        parent::setUp();

        Http::preventStrayRequests();

        // Own directory: otherwise tearDown sweeps REAL offer artifacts.
        $this->offersDir = sys_get_temp_dir().'/dchat-offers-'.uniqid();
        mkdir($this->offersDir, 0755, true);
        config(['dchat.offers_dir' => $this->offersDir]);
    }

    /** HTTP daemon stub. Installed in EACH test, not once in setUp: the first registered fake wins, so a later one is ignored. */
    private function fakeDaemon(?string $blobId = null): void
    {
        Http::fake([
            '*/blobs?*' => Http::response($blobId === null ? ['ok' => true] : ['id' => $blobId]),
            '*' => Http::response(['ok' => true]),
        ]);
    }

    protected function tearDown(): void
    {
        foreach (glob($this->offersDir.'/*.zip') ?: [] as $path) {
            @unlink($path);
        }
        @rmdir($this->offersDir);

        parent::tearDown();
    }

    private function push(): PackagePush
    {
        return app(PackagePush::class);
    }

    /** A real package that exists in this repo and is not protected. */
    private function slugYangBisaDikirim(): array
    {
        foreach (app(PackageCatalog::class)->all() as $item) {
            if (! $item['protected']) {
                return $item;
            }
        }

        $this->markTestSkipped('tak ada paket non-protected terpasang');
    }

    public function test_offering_does_not_send_bytes(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();

        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        $this->assertSame(PackageJob::STATE_OFFERED, $job->state);
        $this->assertFileExists($job->artifact_path);

        // Zip waits on its own disk; the daemon has not been asked to upload anything.
        Http::assertNotSent(fn ($request) => str_contains($request->url(), '/blobs?'));
        Http::assertSent(fn ($request) => str_contains((string) $request->body(), DChatMailbox::TYPE_INSTALL_REQUEST));
    }

    /** An undecided offer has no bytes in the blob store, so it must not be pinned. */
    public function test_undecided_offer_is_not_pinned(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        $this->assertNotContains($job->artifact_sha256, PushedBlobs::inFlight());
    }

    public function test_protected_package_cannot_be_offered(): void
    {
        $this->fakeDaemon();

        try {
            $this->push()->offer(self::PEER, 'plugin', 'dchat');
            $this->fail('paket protected seharusnya ditolak');
        } catch (DChatException $e) {
            $this->assertSame('dchat::errors.protected_package', $e->key);
        }
    }

    public function test_uninstalled_package_is_rejected(): void
    {
        $this->fakeDaemon();

        try {
            $this->push()->offer(self::PEER, 'plugin', 'tak-ada-paket-ini');
            $this->fail('paket yang tak terpasang seharusnya ditolak');
        } catch (DChatException $e) {
            $this->assertSame('dchat::errors.package_not_installed', $e->key);
        }
    }

    public function test_acceptance_pushes_bytes_then_signals_ready(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        event($this->accept($job->job_id, self::PEER));

        $job->refresh();
        $this->assertSame(PackageJob::STATE_SENT, $job->state, (string) $job->reason);
        Http::assertSent(fn ($request) => str_contains($request->url(), '/blobs?'));
        Http::assertSent(fn ($request) => str_contains((string) $request->body(), DChatMailbox::TYPE_INSTALL_READY));
        $this->assertContains($job->artifact_sha256, PushedBlobs::inFlight());
    }

    /** A kernel storing the blob under another id means the bytes are not what was offered. */
    public function test_blob_id_not_matching_sha256_fails_transfer(): void
    {
        $this->fakeDaemon(str_repeat('ff', 32));

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);
        $path = $job->artifact_path;

        event($this->accept($job->job_id, self::PEER));

        $job->refresh();
        $this->assertSame(PackageJob::STATE_FAILED, $job->state);
        $this->assertFileDoesNotExist($path);
        Http::assertNotSent(fn ($request) => str_contains((string) $request->body(), DChatMailbox::TYPE_INSTALL_READY));
    }

    /** Acceptance from another endpoint must not pull a different peer's transfer bytes. */
    public function test_acceptance_from_other_endpoint_is_ignored(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        event($this->accept($job->job_id, self::ASING));

        $this->assertSame(PackageJob::STATE_OFFERED, $job->refresh()->state);
        Http::assertNotSent(fn ($request) => str_contains($request->url(), '/blobs?'));
    }

    public function test_decline_removes_artifact_from_disk(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);
        $path = $job->artifact_path;

        event(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => DChatMailbox::APP,
            'msg_type' => DChatMailbox::TYPE_INSTALL_DECLINE,
            'payload' => json_encode(['job_id' => $job->job_id, 'reason' => 'tidak sekarang']),
            'sender' => self::PEER,
        ]));

        $job->refresh();
        $this->assertSame(PackageJob::STATE_DECLINED, $job->state);
        $this->assertSame('tidak sekarang', $job->reason);
        $this->assertFileDoesNotExist($path);
    }

    private function accept(string $jobId, string $sender): P2pInboundEvent
    {
        return new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => DChatMailbox::APP,
            'msg_type' => DChatMailbox::TYPE_INSTALL_ACCEPT,
            'payload' => json_encode(['job_id' => $jobId]),
            'sender' => $sender,
        ]);
    }
}
