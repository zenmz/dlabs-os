<?php

namespace Tests\Feature\Console;

use App\Commerce\Order\Models\OrderRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

/** Safety net for bytes this DB relies on that never passed the pin point; the daemon is faked. */
class P2pBlobPinsSyncCommandTest extends TestCase
{
    use RefreshDatabase;

    private string $blobDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->blobDir = sys_get_temp_dir().'/blob-pins-'.uniqid();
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

    private function putBlob(string $content): string
    {
        $id = hash('sha256', $content);
        file_put_contents($this->blobDir.'/'.$id, $content);

        return $id;
    }

    public function test_order_payment_proof_is_pinned(): void
    {
        $proof = $this->putBlob('struk transfer');
        OrderRecord::create([
            'order_id' => 'ord-1',
            'role' => 'seller',
            'vertical' => 'license',
            'status' => 'payment_reported',
            'counterparty_endpoint_id' => str_repeat('a', 64),
            'request_json' => ['network_id' => 'x'],
            'payment_reported_json' => ['proof_blob_id' => $proof],
        ]);

        Http::fake([
            '*/blobs/pins' => Http::response(['pinned' => []]),
            '*/blobs/*/pin' => Http::response(['ok' => true]),
        ]);

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();

        Http::assertSent(fn ($r) => str_contains($r->url(), "/blobs/{$proof}/pin")
            && $r->method() === 'PUT'
            && $r['pinned'] === true);
    }

    public function test_payment_proof_without_bytes_is_not_pinned(): void
    {
        // The seller side records `proof_blob_id` before its bytes are fetched; pinning an empty id makes the report lie.
        OrderRecord::create([
            'order_id' => 'ord-2',
            'role' => 'seller',
            'vertical' => 'license',
            'status' => 'payment_reported',
            'counterparty_endpoint_id' => str_repeat('b', 64),
            'request_json' => ['network_id' => 'x'],
            'payment_reported_json' => ['proof_blob_id' => str_repeat('c', 64)],
        ]);

        Http::fake([
            '*/blobs/pins' => Http::response(['pinned' => []]),
            '*/blobs/*/pin' => Http::response(['ok' => true]),
        ]);

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();

        Http::assertNotSent(fn ($r) => str_contains($r->url(), '/pin') && $r->method() === 'PUT');
    }

    public function test_dry_run_does_not_touch_daemon(): void
    {
        $this->putBlob('apa saja');
        Http::fake();

        $this->artisan('p2p:blob-pins:sync --dry-run')->assertSuccessful();

        Http::assertNothingSent();
    }

    public function test_prune_is_off_by_default(): void
    {
        // Extra pins are kept: a leftover pin only holds bytes, a wrong unpin loses them permanently.
        $asing = str_repeat('d', 64);
        Http::fake([
            '*/blobs/pins' => Http::response(['pinned' => [$asing]]),
            '*/blobs/*/pin' => Http::response(['ok' => true]),
        ]);

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();
        Http::assertNotSent(fn ($r) => str_contains($r->url(), '/pin') && $r->method() === 'PUT');

        $this->artisan('p2p:blob-pins:sync --prune')->assertSuccessful();
        Http::assertSent(fn ($r) => str_contains($r->url(), "/blobs/{$asing}/pin")
            && $r->method() === 'PUT'
            && $r['pinned'] === false);
    }

    public function test_dead_daemon_does_not_throw(): void
    {
        // Runs from `p2p:listen` at boot where p2pd may not be serving yet; it must fail quietly.
        $this->putBlob('ada byte');
        Http::fake(fn () => throw new ConnectionException('daemon down'));

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();
    }
}
