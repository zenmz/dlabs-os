<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Listeners\MailboxMessageFoldListener;
use App\Services\P2pService;
use Mockery;
use Mockery\MockInterface;
use RuntimeException;
use Tests\TestCase;

/**
 * A file message arriving via mailbox carries METADATA only; the resident `p2p:listen` listener pulls the bytes.
 * Synthetic P2pInboundEvent frames, no real daemon.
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

    public function test_file_bytes_are_pulled_from_sender_when_not_local(): void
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

        $this->app->make(MailboxMessageFoldListener::class)->handle($this->frame($this->filePayload()));

        $this->assertSame(['peer-a', self::BLOB], $pulled, 'byte ditarik dari penulis pesan, bukan peer lain');
        $this->assertSame('msg:peer-a:1700000000', $folded[0]);
        $this->assertSame(self::BLOB, $folded[1]['file']['id'], 'metadata file ikut tersimpan ke riwayat');
    }

    public function test_bytes_already_local_are_not_pulled_again(): void
    {
        $this->mock(P2pService::class, function (MockInterface $m) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once();
            $m->shouldReceive('blobHas')->with(self::BLOB)->once()->andReturnTrue();
            $m->shouldReceive('blobPull')->never();
        });

        $this->app->make(MailboxMessageFoldListener::class)->handle($this->frame($this->filePayload()));

        $this->addToAssertionCount(1); // the mock expectation (blobPull->never) is the assertion
    }

    public function test_plain_text_message_does_not_touch_blobs(): void
    {
        $this->mock(P2pService::class, function (MockInterface $m) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once();
            $m->shouldReceive('blobHas')->never();
            $m->shouldReceive('blobPull')->never();
        });

        $payload = ['topic' => str_repeat('ab', 32), 'author' => 'peer-a', 'ts' => 1700000000, 'text' => 'halo'];

        $this->app->make(MailboxMessageFoldListener::class)->handle($this->frame($payload));

        $this->addToAssertionCount(1);
    }

    /** An offline sender at pull time is normal: the message is already in history, so do not fail. */
    public function test_unreachable_sender_does_not_fail_message_receipt(): void
    {
        $this->mock(P2pService::class, function (MockInterface $m) {
            $m->shouldReceive('setDocKey')->once();
            $m->shouldReceive('docPut')->once(); // fold STILL happens…
            $m->shouldReceive('blobHas')->once()->andReturnFalse();
            $m->shouldReceive('blobPull')->once()->andThrow(new RuntimeException('peer unreachable'));
        });

        $this->app->make(MailboxMessageFoldListener::class)->handle($this->frame($this->filePayload()));

        // …and the listener does not throw (otherwise p2p:listen goes down).
        $this->assertTrue(true);
    }

    protected function tearDown(): void
    {
        Mockery::close();
        parent::tearDown();
    }
}
