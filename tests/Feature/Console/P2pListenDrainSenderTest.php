<?php

namespace Tests\Feature\Console;

use App\Console\Commands\P2pListen;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Console\OutputStyle;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;
use ReflectionMethod;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\NullOutput;
use Tests\TestCase;

class P2pListenDrainSenderTest extends TestCase
{
    use RefreshDatabase;

    /**
     * Pengurasan inbox WAJIB meneruskan `sender`, sama seperti jalur SSE.
     *
     * Tanpa ini, listener yang menggerbangi sesuatu berdasarkan pengirim (kiriman paket DChat:
     * hanya pengelola boleh memasang paket) melihat frame dari SSE punya `sender` dan
     * frame dari pengurasan tidak — lalu menolak kiriman yang sah tanpa satu pun
     * galat, dan hanya pada kiriman yang mendarat saat tak ada pelanggan SSE.
     *
     * `drainInbox()` dipanggil lewat refleksi karena `handle()` adalah loop tak
     * berujung: satu-satunya alternatifnya menambah opsi ke command produksi demi
     * test.
     */
    public function test_pengurasan_inbox_meneruskan_sender(): void
    {
        $sender = str_repeat('ab', 32);

        Http::preventStrayRequests();
        Http::fake([
            '*/mailbox/inbox*' => Http::response(['items' => [[
                'app' => 'dchat',
                'msg_type' => 'install-request',
                'id' => 'install:JOB-1',
                'payload' => '{"job_id":"JOB-1"}',
                'sender' => $sender,
            ]]]),
            '*/mailbox/ack' => Http::response(['ok' => true]),
        ]);

        $diterima = [];
        Event::listen(P2pInboundEvent::class, function (P2pInboundEvent $e) use (&$diterima) {
            $diterima[] = $e->payload;
        });

        $command = app(P2pListen::class);
        $command->setOutput(new OutputStyle(
            new ArrayInput([]),
            new NullOutput,
        ));

        $drain = new ReflectionMethod($command, 'drainInbox');
        $drain->invoke($command, app(P2pService::class));

        $this->assertCount(1, $diterima);
        $this->assertSame('mailbox', $diterima[0]['type']);
        $this->assertSame($sender, $diterima[0]['sender'] ?? null);
    }
}
