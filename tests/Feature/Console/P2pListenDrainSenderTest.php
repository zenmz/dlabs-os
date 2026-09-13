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
use Symfony\Component\Console\Output\BufferedOutput;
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
     *
     * DUA PILIHAN YANG MEMBUAT TEST INI TAK LAGI BERGANTUNG KEADAAN. `Event::fake` dipakai
     * alih-alih mendaftarkan closure sendiri: closure test selalu terdaftar PALING AKHIR di
     * belakang 19 listener produksi, dan satu di antaranya yang melempar membuat
     * `drainInbox()` melompat ke item berikutnya — closure-nya tak pernah dipanggil, dan
     * gejalanya cuma "actual size 0". Keluaran command ditampung `BufferedOutput`, bukan
     * dibuang ke `NullOutput`: kalau pengurasan gagal membaca inbox ia MEMPERINGATKAN lalu
     * kembali diam-diam, jadi tanpa ditampung kegagalan jenis itu juga menyamar jadi 0.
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

        Event::fake([P2pInboundEvent::class]);

        $command = app(P2pListen::class);
        $keluaran = new BufferedOutput;
        $command->setOutput(new OutputStyle(new ArrayInput([]), $keluaran));

        $drain = new ReflectionMethod($command, 'drainInbox');
        $drain->invoke($command, app(P2pService::class));

        $this->assertStringNotContainsString(
            'inbox daemon belum bisa dibaca',
            $keluaran->fetch(),
            'Pengurasan gagal membaca inbox — periksa fake HTTP-nya, bukan payload event.'
        );

        Event::assertDispatched(
            P2pInboundEvent::class,
            fn (P2pInboundEvent $e) => $e->payload['type'] === 'mailbox'
                && ($e->payload['sender'] ?? null) === $sender,
        );
    }
}
