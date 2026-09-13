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

/** Sisi PENGIRIM: byte tak boleh bergerak sebelum tawarannya diterima. */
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

        // Direktori sendiri: tanpa ini tearDown menyapu artefak tawaran SUNGGUHAN.
        $this->offersDir = sys_get_temp_dir().'/dchat-offers-'.uniqid();
        mkdir($this->offersDir, 0755, true);
        config(['dchat.offers_dir' => $this->offersDir]);
    }

    /**
     * Stub HTTP daemon. Dipasang di TIAP test, bukan sekali di setUp: stub yang terdaftar
     * lebih dulu yang menang, jadi fake kedua di tengah test tak pernah menimpanya — dan
     * test yang mengandalkan itu lulus karena alasan yang salah.
     */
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

    /** Paket nyata yang pasti ada di repo ini dan tidak protected. */
    private function slugYangBisaDikirim(): array
    {
        foreach (app(PackageCatalog::class)->all() as $item) {
            if (! $item['protected']) {
                return $item;
            }
        }

        $this->markTestSkipped('tak ada paket non-protected terpasang');
    }

    public function test_menawarkan_tidak_mengirim_byte(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();

        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        $this->assertSame(PackageJob::STATE_OFFERED, $job->state);
        $this->assertFileExists($job->artifact_path);

        // Zip menunggu di disk sendiri; daemon belum diminta mengunggah apa pun.
        Http::assertNotSent(fn ($request) => str_contains($request->url(), '/blobs?'));
        Http::assertSent(fn ($request) => str_contains((string) $request->body(), DChatMailbox::TYPE_INSTALL_REQUEST));
    }

    /** Tawaran yang belum diputuskan tak punya byte di blob store — jadi tak boleh dipin. */
    public function test_tawaran_belum_diputuskan_tidak_dipin(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        $this->assertNotContains($job->artifact_sha256, PushedBlobs::inFlight());
    }

    public function test_paket_protected_tak_bisa_ditawarkan(): void
    {
        $this->fakeDaemon();

        try {
            $this->push()->offer(self::PEER, 'plugin', 'dchat');
            $this->fail('paket protected seharusnya ditolak');
        } catch (DChatException $e) {
            $this->assertSame('dchat::errors.protected_package', $e->key);
        }
    }

    public function test_paket_yang_tak_terpasang_ditolak(): void
    {
        $this->fakeDaemon();

        try {
            $this->push()->offer(self::PEER, 'plugin', 'tak-ada-paket-ini');
            $this->fail('paket yang tak terpasang seharusnya ditolak');
        } catch (DChatException $e) {
            $this->assertSame('dchat::errors.package_not_installed', $e->key);
        }
    }

    public function test_penerimaan_mendorong_byte_lalu_mengabari_siap(): void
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

    /** Kernel yang menyimpan blob dengan id lain berarti byte-nya bukan yang ditawarkan. */
    public function test_id_blob_yang_tak_cocok_sha256_menggagalkan_kiriman(): void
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

    /** Penerimaan dari endpoint lain tak boleh menarik byte kiriman milik peer lain. */
    public function test_penerimaan_dari_endpoint_lain_diabaikan(): void
    {
        $this->fakeDaemon();

        $item = $this->slugYangBisaDikirim();
        $job = $this->push()->offer(self::PEER, $item['type'], $item['slug']);

        event($this->accept($job->job_id, self::ASING));

        $this->assertSame(PackageJob::STATE_OFFERED, $job->refresh()->state);
        Http::assertNotSent(fn ($request) => str_contains($request->url(), '/blobs?'));
    }

    public function test_penolakan_membuang_artefak_dari_disk(): void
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
