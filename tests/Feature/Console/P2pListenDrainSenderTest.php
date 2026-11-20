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

    // drainInbox() must forward `sender` like the SSE path, or listeners gating on it reject valid drained items.
    // Event::fake and a buffered output keep this independent of the 19 production listeners and of silent inbox-read warnings.
    public function test_inbox_drain_forwards_sender(): void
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
            'daemon inbox not readable yet',
            $keluaran->fetch(),
            'Draining failed to read the inbox: check the HTTP fake, not the event payload.'
        );

        Event::assertDispatched(
            P2pInboundEvent::class,
            fn (P2pInboundEvent $e) => $e->payload['type'] === 'mailbox'
                && ($e->payload['sender'] ?? null) === $sender,
        );
    }
}
