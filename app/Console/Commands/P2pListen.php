<?php

namespace App\Console\Commands;

use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\Events\P2pInboundEvent;
use App\Models\Setting;
use App\Services\P2pService;
use Illuminate\Console\Command;
use Illuminate\Database\QueryException;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Http;
use PDOException;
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

    public const PARK_AFTER_MINUTES = 60;

    public const DEAD_LETTER_PAYLOAD_MAX = 65536;

    /** Agent-mesh sweeper cadence (seconds); this resident process is the one place that runs it on every node. */
    private const SWEEP_EVERY = 60.0;

    private float $lastSweep = 0.0;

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
            $this->maybeSweep();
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
                if (! $this->parkAfterRepeatedFailure($item, $app, $id, $e)) {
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

    /**
     * Listeners rethrow transient errors so the item is replayed. One that keeps failing for at least
     * PARK_AFTER_MINUTES and MAX_ITEM_FAILURES drains is moved to `p2p_mailbox_dead_letters` and acked, so it stops
     * replaying; database and connection errors never park, since they mean this node, not the item, is broken.
     *
     * @param  array<string, mixed>  $item
     */
    private function parkAfterRepeatedFailure(array $item, string $app, string $id, Throwable $e): bool
    {
        // a listener may wrap the real cause, so the whole chain is checked
        for ($cause = $e; $cause !== null; $cause = $cause->getPrevious()) {
            if ($cause instanceof QueryException || $cause instanceof PDOException || $cause instanceof ConnectionException) {
                return false;
            }
        }
        $key = 'p2p:listen:failures:'.hash('sha256', (string) json_encode([$app, $id]));
        $seen = (array) Cache::get($key, []);
        $failures = (int) ($seen['failures'] ?? 0) + 1;
        $first = (int) ($seen['first'] ?? now()->getTimestamp());
        if ($failures < self::MAX_ITEM_FAILURES || $first > now()->subMinutes(self::PARK_AFTER_MINUTES)->getTimestamp()) {
            Cache::put($key, ['failures' => $failures, 'first' => $first], now()->addDays(7));

            return false;
        }
        try {
            DB::table('p2p_mailbox_dead_letters')->insert([
                'app' => $app,
                'item_id' => $id,
                'msg_type' => isset($item['msg_type']) ? mb_substr((string) $item['msg_type'], 0, 64) : null,
                'sender' => isset($item['sender']) ? mb_substr((string) $item['sender'], 0, 64) : null,
                'payload' => isset($item['payload']) ? mb_strcut((string) $item['payload'], 0, self::DEAD_LETTER_PAYLOAD_MAX, 'UTF-8') : null,
                'payload_truncated' => isset($item['payload']) && strlen((string) $item['payload']) > self::DEAD_LETTER_PAYLOAD_MAX,
                'error' => mb_substr($e::class.': '.$e->getMessage(), 0, 2000),
                'failures' => $failures,
                'first_failed_at' => Carbon::createFromTimestamp($first),
                'parked_at' => now(),
            ]);
        } catch (Throwable $storeFailed) {
            // without the dead letter the item must stay in the inbox, or it would be lost
            report($storeFailed);

            return false;
        }
        Cache::forget($key);
        report($e);
        $this->error("p2p:listen — parked mailbox item {$app}/{$id} in p2p_mailbox_dead_letters after {$failures} failures.");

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
            $this->maybeSweep();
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

    /** Runs `AgentMeshSweeper::tick()` at most once per SWEEP_EVERY, only when the agent mesh provider is registered. */
    private function maybeSweep(): void
    {
        $now = microtime(true);
        if ($now - $this->lastSweep < self::SWEEP_EVERY || ! app()->bound(AgentMeshSweeper::class)) {
            return;
        }
        $this->lastSweep = $now;
        try {
            $counts = array_filter(app(AgentMeshSweeper::class)->tick());
            if ($counts !== []) {
                $this->line('p2p:listen — agent mesh sweep: '.json_encode($counts));
            }
        } catch (Throwable $e) {
            $this->warn('p2p:listen — agent mesh sweep failed: '.$e->getMessage());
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
