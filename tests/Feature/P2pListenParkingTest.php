<?php

use App\Console\Commands\P2pListen;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Console\OutputStyle;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\NullOutput;

it('acks a mailbox item whose handler keeps failing after a bounded number of replays', function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/mailbox/inbox*' => Http::response(['items' => [['app' => 'dagent', 'id' => 'bad-1', 'msg_type' => 'x', 'payload' => '{}', 'sender' => 'peer']]]),
        'p2pd.test/mailbox/ack' => Http::response(['ok' => true]),
    ]);
    Event::listen(P2pInboundEvent::class, fn () => throw new RuntimeException('always fails'));
    $command = app(P2pListen::class);
    $command->setOutput(new OutputStyle(new ArrayInput([]), new NullOutput));
    $drain = fn () => (new ReflectionMethod($command, 'drainInbox'))->invoke($command, app(P2pService::class));
    $acks = fn () => Http::recorded(fn (Request $r) => str_ends_with($r->url(), '/mailbox/ack'))->count();

    foreach (range(1, P2pListen::MAX_ITEM_FAILURES - 1) as $ignored) {
        $drain();
    }
    expect($acks())->toBe(0);

    $drain();
    expect($acks())->toBe(1);
});
