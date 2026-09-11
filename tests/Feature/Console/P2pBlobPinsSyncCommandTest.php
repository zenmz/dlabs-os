<?php

namespace Tests\Feature\Console;

use App\Commerce\Order\Models\OrderRecord;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

/**
 * `p2p:blob-pins:sync` — jaring pengaman untuk byte yang DB ini andalkan tapi tak pernah lewat
 * titik pin (warisan sebelum fitur ini, dan bukti bayar sisi penjual yang byte-nya baru ditarik
 * FE belakangan). Daemon di-fake; yang diuji orkestrasinya.
 */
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

    public function test_bukti_bayar_order_ikut_disematkan(): void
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

    public function test_bukti_bayar_tanpa_byte_tak_disematkan(): void
    {
        // Sisi penjual mencatat `proof_blob_id` SEBELUM byte-nya ditarik. Mem-pin id yang belum
        // ada isinya tak berbahaya, tapi membuat laporan berbohong soal apa yang dijaga.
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

    public function test_dry_run_tak_menyentuh_daemon(): void
    {
        $this->putBlob('apa saja');
        Http::fake();

        $this->artisan('p2p:blob-pins:sync --dry-run')->assertSuccessful();

        Http::assertNothingSent();
    }

    public function test_prune_mati_secara_default(): void
    {
        // Pin berlebih dibiarkan: menyisakan pin cuma menahan byte, mencabut pin yang salah
        // membuat byte hilang permanen.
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

    public function test_daemon_mati_tak_melempar(): void
    {
        // Perintah ini jalan dari `p2p:listen` saat boot — p2pd bisa saja belum melayani.
        // Ia harus gagal diam-diam, bukan membunuh proses residen.
        $this->putBlob('ada byte');
        Http::fake(fn () => throw new ConnectionException('daemon mati'));

        $this->artisan('p2p:blob-pins:sync')->assertSuccessful();
    }
}
