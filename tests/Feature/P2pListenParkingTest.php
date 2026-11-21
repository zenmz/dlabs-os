<?php

use App\Console\Commands\P2pListen;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Console\OutputStyle;
use Illuminate\Database\QueryException;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\NullOutput;

beforeEach(function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/mailbox/inbox*' => Http::response(['items' => [['app' => 'dagent', 'id' => 'bad-1', 'msg_type' => 'x', 'payload' => '{"k":1}', 'sender' => 'peer']]]),
        'p2pd.test/mailbox/ack' => Http::response(['ok' => true]),
    ]);
});

function p2pListenDrain(): Closure
{
    $command = app(P2pListen::class);
    $command->setOutput(new OutputStyle(new ArrayInput([]), new NullOutput));

    return fn () => (new ReflectionMethod($command, 'drainInbox'))->invoke($command, app(P2pService::class));
}

function p2pListenAcks(): int
{
    return Http::recorded(fn (Request $r) => str_ends_with($r->url(), '/mailbox/ack'))->count();
}

it('parks an always-failing item only after enough failures and an hour, keeping it as a dead letter', function () {
    Event::listen(P2pInboundEvent::class, fn () => throw new RuntimeException('always fails'));
    $drain = p2pListenDrain();

    foreach (range(1, P2pListen::MAX_ITEM_FAILURES + 2) as $ignored) {
        $drain();
    }
    expect(p2pListenAcks())->toBe(0);

    $this->travel(P2pListen::PARK_AFTER_MINUTES + 1)->minutes();
    $drain();

    expect(p2pListenAcks())->toBe(1);
    $letter = DB::table('p2p_mailbox_dead_letters')->first();
    expect($letter->app)->toBe('dagent')->and($letter->item_id)->toBe('bad-1')->and($letter->payload)->toBe('{"k":1}')
        ->and($letter->error)->toContain('always fails')->and((int) $letter->failures)->toBe(P2pListen::MAX_ITEM_FAILURES + 3);
});

it('never parks an item that fails on a database or connection error', function () {
    Event::listen(P2pInboundEvent::class, fn () => throw new QueryException('sqlite', 'select 1', [], new PDOException('database is locked')));
    $drain = p2pListenDrain();

    foreach (range(1, P2pListen::MAX_ITEM_FAILURES + 1) as $ignored) {
        $drain();
    }
    $this->travel(2)->hours();
    $drain();

    expect(p2pListenAcks())->toBe(0)->and(DB::table('p2p_mailbox_dead_letters')->count())->toBe(0);
});

it('never parks when the database error is wrapped by the listener', function () {
    Event::listen(P2pInboundEvent::class, fn () => throw new RuntimeException('handler failed', 0, new QueryException('sqlite', 'select 1', [], new PDOException('locked'))));
    $drain = p2pListenDrain();
    foreach (range(1, P2pListen::MAX_ITEM_FAILURES) as $ignored) {
        $drain();
    }
    $this->travel(2)->hours();
    $drain();

    expect(p2pListenAcks())->toBe(0);
});

it('caps a dead letter payload at 64 KB and marks it truncated', function () {
    $big = str_repeat('é', 40000);
    Http::fake(['p2pd2.test/mailbox/inbox*' => Http::response(['items' => [['app' => 'dagent', 'id' => 'big-1', 'msg_type' => 'x', 'payload' => $big, 'sender' => 'peer']]]),
        'p2pd2.test/mailbox/ack' => Http::response(['ok' => true])]);
    config(['p2p.daemon_base' => 'http://p2pd2.test']);
    Event::listen(P2pInboundEvent::class, fn () => throw new RuntimeException('always fails'));
    $drain = p2pListenDrain();
    foreach (range(1, P2pListen::MAX_ITEM_FAILURES) as $ignored) {
        $drain();
    }
    $this->travel(P2pListen::PARK_AFTER_MINUTES + 1)->minutes();
    $drain();

    $letter = DB::table('p2p_mailbox_dead_letters')->first();
    expect(strlen($letter->payload))->toBeLessThanOrEqual(P2pListen::DEAD_LETTER_PAYLOAD_MAX)
        ->and(mb_check_encoding($letter->payload, 'UTF-8'))->toBeTrue()
        ->and((bool) $letter->payload_truncated)->toBeTrue();
});
