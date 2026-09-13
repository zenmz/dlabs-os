<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Listeners\DChatMessageMailboxListener;
use App\Services\P2pService;
use Mockery;
use Mockery\MockInterface;
use RuntimeException;
use Tests\TestCase;

/**
 * Pesan file yang tiba lewat mailbox membawa METADATA-nya saja; byte-nya masih di pengirim.
 * Listener yang sama (residen lewat `p2p:listen`) yang menariknya, supaya berkas ikut mendarat
 * tanpa perlu ada tab browser terbuka. Frame P2pInboundEvent sintetis, tanpa daemon nyata —
 * pola sama LicenseOrderMailboxListenerTest.
 */
class DChatFileBytePullTest extends TestCase
{
    private const BLOB = 'aa11bb22cc33dd44ee55ff66aa77bb88cc99dd00ee11ff22aa33bb44cc55dd66';

    private function frame(array $payload): P2pInboundEvent
    {
        return new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => 'dchat',
            'msg_type' => 'msg',
            'id' => 'peer-a:1700000000',
            'payload' => json_encode($payload),
        ]);
    }

    private function filePayload(): array
    {
        return [
            'topic' => str_repeat('ab', 32),
            'author' => 'peer-a',
            'ts' => 1700000000,
            'file' => ['name' => 'foto.jpg', 'size' => 1234, 'id' => self::BLOB, 'media' => 'image'],
        ];
    }

    public function test_byte_file_ditarik_dari_pengirim_saat_belum_ada_lokal(): void
    {
        $pulled = [];
        $folded = null;

        $this->mock(P2pService::class, function (MockInterface $m) use (&$pulled, &$folded) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once()->andReturnUsing(function ($topic, $key, $value) use (&$folded) {
                $folded = [$key, $value];
            });
            $m->shouldReceive('blobHas')->with(self::BLOB)->once()->andReturnFalse();
            $m->shouldReceive('blobPull')->once()->andReturnUsing(function ($peer, $id) use (&$pulled) {
                $pulled = [$peer, $id];

                return true;
            });
        });

        $this->app->make(DChatMessageMailboxListener::class)->handle($this->frame($this->filePayload()));

        $this->assertSame(['peer-a', self::BLOB], $pulled, 'byte ditarik dari penulis pesan, bukan peer lain');
        $this->assertSame('msg:peer-a:1700000000', $folded[0]);
        $this->assertSame(self::BLOB, $folded[1]['file']['id'], 'metadata file ikut tersimpan ke riwayat');
    }

    public function test_byte_yang_sudah_ada_lokal_tak_ditarik_ulang(): void
    {
        $this->mock(P2pService::class, function (MockInterface $m) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once();
            $m->shouldReceive('blobHas')->with(self::BLOB)->once()->andReturnTrue();
            $m->shouldReceive('blobPull')->never();
        });

        $this->app->make(DChatMessageMailboxListener::class)->handle($this->frame($this->filePayload()));

        $this->addToAssertionCount(1); // ekspektasi mock (blobPull->never) yang jadi assertion-nya
    }

    public function test_pesan_teks_biasa_tak_menyentuh_blob(): void
    {
        $this->mock(P2pService::class, function (MockInterface $m) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once();
            $m->shouldReceive('blobHas')->never();
            $m->shouldReceive('blobPull')->never();
        });

        $payload = ['topic' => str_repeat('ab', 32), 'author' => 'peer-a', 'ts' => 1700000000, 'text' => 'halo'];

        $this->app->make(DChatMessageMailboxListener::class)->handle($this->frame($payload));

        $this->addToAssertionCount(1);
    }

    /** Pengirim offline saat byte ditarik itu WAJAR — pesannya sudah masuk riwayat, jangan ikut gagal. */
    public function test_pengirim_tak_terjangkau_tidak_menggagalkan_penerimaan_pesan(): void
    {
        $this->mock(P2pService::class, function (MockInterface $m) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once(); // fold TETAP terjadi…
            $m->shouldReceive('blobHas')->once()->andReturnFalse();
            $m->shouldReceive('blobPull')->once()->andThrow(new RuntimeException('peer tak terjangkau'));
        });

        $this->app->make(DChatMessageMailboxListener::class)->handle($this->frame($this->filePayload()));

        // …dan listener tidak melempar keluar (kalau melempar, p2p:listen ikut jatuh).
        $this->assertTrue(true);
    }

    protected function tearDown(): void
    {
        Mockery::close();
        parent::tearDown();
    }
}
