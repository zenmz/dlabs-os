<?php

namespace App\Console\Commands;

use App\Events\P2pInboundEvent;
use App\Models\Setting;
use App\Services\P2pService;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Throwable;

/** Resident process: streams p2pd SSE `/events` and dispatches each as P2pInboundEvent, so AI paths react without an open tab. */
class P2pListen extends Command
{
    protected $signature = 'p2p:listen';

    protected $description = 'Continuously listen to the p2pd daemon SSE /events and dispatch P2pInboundEvent';

    /** Minimum gap between drains triggered by a `lagged` frame (seconds). */
    private const LAGGED_DRAIN_MIN_GAP = 5.0;

    private float $laggedDrainTerakhir = 0.0;

    public const MAX_ITEM_FAILURES = 5;

    public function handle(P2pService $p2p): int
    {
        // Seed the daemon config.json once at boot; this process starts alongside p2pd everywhere and needs no UI.
        try {
            $p2p->writeDaemonConfig();
            $this->info('p2p:listen — daemon config.json seeded (presence_url/relay/trusted_ca).');
        } catch (Throwable $e) {
            $this->warn('p2p:listen — failed to seed config.json: '.$e->getMessage());
        }

        // Once at boot too: covers legacy blobs the write-point pins never saw (kernel adoption grace is 14 days).
        try {
            $this->callSilently('p2p:blob-pins:sync');
            $this->info('p2p:listen — blob pins aligned with the DB.');
        } catch (Throwable $e) {
            $this->warn('p2p:listen — failed to align blob pins: '.$e->getMessage());
        }

        $base = rtrim((string) config('p2p.daemon_base'), '/');
        $delay = 1;

        while (true) {
            try {
                // Drain before every (re)connect: SSE has no memory, and the daemon dedupe rejects resends.
                $this->drainInbox($p2p);

                $this->info("p2p:listen — connecting to {$base}/events …");
                $this->listenOnce($base, $p2p);
                $delay = 1; // connected once: reset backoff
            } catch (Throwable $e) {
                $this->warn("p2p:listen — SSE connection dropped ({$e->getMessage()}), retrying in {$delay}s");
            }
            sleep($delay);
            $delay = min($delay * 2, 30);
        }
    }

    /** Replays pending mailbox items through the SSE event path, acking one by one so a mid-drain crash does not replay processed entries. */
    private function drainInbox(P2pService $p2p): void
    {
        try {
            $items = $p2p->mailboxInbox();
        } catch (Throwable $e) {
            // Daemon not up yet on first boot is normal; the next round drains again.
            $this->warn('p2p:listen — daemon inbox not readable yet: '.$e->getMessage());

            return;
        }

        $n = 0;
        foreach ($items as $item) {
            $app = (string) ($item['app'] ?? '');
            $id = (string) ($item['id'] ?? '');
            if ($app === '' || $id === '') {
                continue;
            }
            try {
                event(new P2pInboundEvent([
                    'type' => 'mailbox',
                    'app' => $app,
                    'msg_type' => (string) ($item['msg_type'] ?? ''),
                    'id' => $id,
                    'payload' => (string) ($item['payload'] ?? ''),
                    // Sender-gated listeners expect the same fields as SSE frames.
                    'sender' => (string) ($item['sender'] ?? ''),
                ]));
            } catch (Throwable $e) {
                $this->warn("p2p:listen — failed to process mailbox item {$app}/{$id}: ".$e->getMessage());
                if (! $this->parkAfterRepeatedFailure($p2p, $app, $id, $e)) {
                    continue;
                }
            }
            $this->ackMailbox($p2p, $app, $id);
            $n++;
        }

        if ($n > 0) {
            $this->info("p2p:listen — {$n} pending mailbox items replayed from the daemon inbox.");
        }
    }

    /** Listeners rethrow transient errors so the item is replayed; after MAX_ITEM_FAILURES it is reported and acked instead of replaying forever. */
    private function parkAfterRepeatedFailure(P2pService $p2p, string $app, string $id, Throwable $e): bool
    {
        $key = 'p2p:listen:failures:'.hash('sha256', $app.'/'.$id);
        $failures = (int) Cache::get($key, 0) + 1;
        if ($failures < self::MAX_ITEM_FAILURES) {
            Cache::put($key, $failures, now()->addDay());

            return false;
        }
        Cache::forget($key);
        report($e);
        $this->error("p2p:listen — parked mailbox item {$app}/{$id} after {$failures} failures.");

        return true;
    }

    /** Also called on the SSE path: the daemon stores every item, and without acks each reconnect replays the backlog. */
    private function ackMailbox(P2pService $p2p, string $app, string $id): void
    {
        try {
            $p2p->mailboxAck([['app' => $app, 'id' => $id]]);
        } catch (Throwable $e) {
            // Failed ack leaves the entry for replay; listeners must be idempotent on `id`.
            $this->warn("p2p:listen — failed to ack {$app}/{$id}: ".$e->getMessage());
        }
    }

    /** Opens the SSE stream, parses `data: {...}` framing, dispatches each data line as an event. */
    private function listenOnce(string $base, P2pService $p2p): void
    {
        // read_timeout 0 makes every idle fread fail on Windows; p2pd sends an SSE keep-alive every 15s.
        $response = Http::withOptions(['stream' => true, 'read_timeout' => 60])
            ->connectTimeout(10)
            ->timeout(0)
            ->get("{$base}/events");

        $body = $response->toPsrResponse()->getBody();
        $buffer = '';

        while (! $body->eof()) {
            $chunk = $body->read(4096);
            if ($chunk === '') {
                usleep(20_000); // stream idle: avoid busy-spinning

                continue;
            }
            $buffer .= $chunk;

            while (($pos = strpos($buffer, "\n\n")) !== false) {
                $frame = substr($buffer, 0, $pos);
                $buffer = substr($buffer, $pos + 2);
                $this->handleFrame($frame, $p2p);
            }
        }
    }

    private function handleFrame(string $frame, P2pService $p2p): void
    {
        foreach (explode("\n", $frame) as $line) {
            if (! str_starts_with($line, 'data:')) {
                continue;
            }
            $payload = json_decode(trim(substr($line, 5)), true);
            if (! is_array($payload)) {
                continue;
            }
            $type = $payload['type'] ?? '?';
            $this->line('  <- '.$type);
            // `identity` mirrors the daemon-born nickname (source of truth); PHP only copies it to Setting.
            if ($type === 'identity') {
                $this->mirrorEffectiveNickname($payload['nickname'] ?? null);

                continue;
            }
            // The connection is still alive so the reconnect drain will not fire; this is the only chance.
            if ($type === 'lagged') {
                $n = (int) ($payload['dropped'] ?? 0);
                // Floor: draining blocks the SSE read loop, which itself causes the next `lagged`.
                $sekarang = microtime(true);
                if ($sekarang - $this->laggedDrainTerakhir < self::LAGGED_DRAIN_MIN_GAP) {
                    $this->warn("p2p:listen — lagged again ({$n} events); drain skipped (just ran).");

                    continue;
                }
                $this->laggedDrainTerakhir = $sekarang;
                $this->warn("p2p:listen — lagged, daemon dropped {$n} events; draining inbox.");
                $this->drainInbox($p2p);

                continue;
            }
            event(new P2pInboundEvent($payload));

            // SSE items also have a durable inbox copy; ack here or the backlog replays on every reconnect.
            if (($payload['type'] ?? '') === 'mailbox') {
                $app = (string) ($payload['app'] ?? '');
                $id = (string) ($payload['id'] ?? '');
                if ($app !== '' && $id !== '') {
                    $this->ackMailbox($p2p, $app, $id);
                }
            }
        }
    }

    /** Mirrors the daemon nickname into Setting `p2p_effective_nickname`; empty is ignored. */
    private function mirrorEffectiveNickname(mixed $nickname): void
    {
        $nickname = trim((string) ($nickname ?? ''));
        if ($nickname === '') {
            return;
        }
        Setting::updateOrCreate(['key' => 'p2p_effective_nickname'], ['value' => $nickname]);
    }
}
