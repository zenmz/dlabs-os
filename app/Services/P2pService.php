<?php

namespace App\Services;

use App\Models\Setting;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Log;
use Throwable;

/** Control-plane bridge between Laravel and the p2pd daemon; realtime messaging stays browser-to-daemon. */
class P2pService
{
    private const RELAY_KEY = 'p2p_config';

    public const DEFAULT_PRESENCE_URL = 'http://dietnyaman.co.id:8084';

    public function daemonBase(): string
    {
        return rtrim((string) config('p2p.daemon_base'), '/');
    }

    /** Daemon base URL handed to the browser; differs from daemonBase() behind e.g. Docker port-mapping. */
    public function publicDaemonBase(): string
    {
        return rtrim((string) config('p2p.daemon_base_public'), '/');
    }

    /**
     * Raw contact list from the daemon CRDT doc; display-name resolution is left to the frontend.
     *
     * `$includeStale` defaults to true because callers use this as a decision predicate
     * (OrderMessenger::send, ResolvesFeedBootstrapMembers); only the display layer hides stale contacts.
     * `$timeoutSeconds` null = HTTP client default.
     */
    public function listContacts(bool $includeStale = true, ?int $timeoutSeconds = null): array
    {
        $request = Http::acceptJson();
        if ($timeoutSeconds !== null && $timeoutSeconds > 0) {
            $request = $request->timeout($timeoutSeconds)->connectTimeout(min(1, $timeoutSeconds));
        }

        return $request
            ->get($this->daemonBase().'/crdt/contacts', $includeStale ? ['include_stale' => 1] : [])
            ->throw()
            ->json('contacts', []);
    }

    /** Upsert a contact in the daemon CRDT store; `$trusted` only from physical-proof paths (mDNS neighbor or verified QR nonce). */
    public function addContact(string $endpointId, bool $trusted = false, ?string $qrNonce = null): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/crdt/contacts', [
                'endpoint_id' => $endpointId,
                'trusted' => $trusted,
                'qr_nonce' => $qrNonce,
            ])
            ->throw();
    }

    /** Issue a short-lived (2 min) QR trust-binding nonce for the side that displays the QR. */
    public function issueTrustQrNonce(): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/trust/qr/issue')
            ->throw()
            ->json();
    }

    /** Server-side search of the contact directory. */
    public function searchContacts(string $q, int $limit = 20): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/crdt/contacts/search', ['q' => $q, 'limit' => $limit])
            ->throw()
            ->json('contacts', []);
    }

    /** Set/clear the local name override. */
    public function setLocalName(string $endpointId, ?string $localName): void
    {
        Http::acceptJson()
            ->put($this->daemonBase().'/crdt/contacts/'.$endpointId.'/local-name', [
                'local_name' => $localName,
            ])
            ->throw();
    }

    /** Remove a contact from the daemon CRDT store. */
    public function removeContact(string $endpointId): void
    {
        Http::acceptJson()
            ->delete($this->daemonBase().'/crdt/contacts/'.$endpointId)
            ->throw();
    }

    /** Whether an endpoint_id is registered in the daemon contact directory. */
    public function isKnownContact(string $endpointId): bool
    {
        if ($endpointId === '') {
            return false;
        }

        try {
            $contacts = $this->listContacts(includeStale: true);
        } catch (Throwable) {
            return false;
        }

        return in_array($endpointId, array_column($contacts, 'endpoint_id'), true);
    }

    /** Auto-connect contact endpoint_ids; a local daemon preference, not synced. */
    public function listPins(): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/pins')
            ->throw()
            ->json('pinned', []);
    }

    /** Set/clear auto-connect for one contact. */
    public function setPin(string $endpointId, bool $pinned): void
    {
        Http::acceptJson()
            ->put($this->daemonBase().'/pins/'.$endpointId, ['pinned' => $pinned])
            ->throw();
    }

    /** WebRTC ICE servers: Setting override, else config, plus optional time-limited TURN credentials. */
    public function iceServers(): array
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['ice'] ?? null;
        $servers = $override ?: (array) config('p2p.ice');

        // Coturn REST scheme (`use-auth-secret`): short-lived credential, the shared secret never reaches the browser.
        $turnUrls = array_values(array_filter(array_map('trim', explode(',', (string) config('p2p.turn.urls')))));
        $secret = (string) config('p2p.turn.secret');
        if ($turnUrls && $secret !== '') {
            $ttl = max(60, (int) config('p2p.turn.ttl', 3600));
            $username = (time() + $ttl).':'.((string) (config('p2p.turn.label') ?: 'dlabs'));
            $servers[] = [
                'urls' => $turnUrls,
                'username' => $username,
                'credential' => base64_encode(hash_hmac('sha1', $username, $secret, true)),
            ];
        }

        return $servers;
    }

    /** Effective iroh relay: Setting override, else config default. */
    public function relayUrl(): string
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['relay_url'] ?? null;

        return $override !== null ? (string) $override : (string) config('p2p.relay_url');
    }

    /** Save the relay override and rewrite the daemon config.json. */
    public function setRelayUrl(string $url): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $state['relay_url'] = $url;
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    /** Presence cache URL: Setting override or config default; stale Cloudflare Worker values are discarded. */
    public function presenceUrl(): string
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['presence_url'] ?? null;
        if ($override !== null && (string) $override !== '' && ! str_contains((string) $override, 'presence.dlabs.id')) {
            return (string) $override;
        }

        return (string) config('p2p.presence_url', self::DEFAULT_PRESENCE_URL);
    }

    /**
     * Broadcast handle, kept separate from `user_display_name` so the personal name is not exposed.
     * Source order: user override, realtime mirror from `p2p:listen`, then one on-demand `GET /identity`.
     * `$timeoutSeconds` limits the last step; null = HTTP client default.
     */
    public function presenceNickname(?int $timeoutSeconds = null): string
    {
        $override = trim((string) (Setting::where('key', 'p2p_nickname')->value('value') ?? ''));
        if ($override !== '') {
            return $override;
        }

        $mirror = trim((string) (Setting::where('key', 'p2p_effective_nickname')->value('value') ?? ''));
        if ($mirror !== '') {
            return $mirror;
        }

        $request = Http::acceptJson();
        if ($timeoutSeconds !== null && $timeoutSeconds > 0) {
            $request = $request->timeout($timeoutSeconds)->connectTimeout(min(1, $timeoutSeconds));
        }

        try {
            return trim((string) $request
                ->get($this->daemonBase().'/identity')
                ->json('nickname', ''));
        } catch (Throwable) {
            return '';
        }
    }

    /** Set the broadcast nickname manually and nudge the daemon to propagate it immediately. */
    public function setPresenceNickname(string $nickname): void
    {
        Setting::updateOrCreate(['key' => 'p2p_nickname'], ['value' => trim($nickname)]);
        $this->writeDaemonConfig();
        $this->refreshDaemonNickname();
    }

    /** Nudge the daemon to re-read the nickname from config.json; best-effort. */
    public function refreshDaemonNickname(): void
    {
        try {
            Http::acceptJson()->post($this->daemonBase().'/config/nickname/refresh');
        } catch (Throwable) {
            // non-fatal: the next heartbeat propagates it
        }
    }

    /** Send one mailbox message (1:1, ECDH-encrypted in the daemon); array payloads are JSON-encoded. */
    public function mailboxSend(string $recipient, string $app, string $type, string $id, array|string $payload): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/mailbox/send', [
                'recipient' => $recipient,
                'app' => $app,
                'type' => $type,
                'id' => $id,
                'payload' => is_array($payload) ? json_encode($payload) : $payload,
            ])
            ->throw();
    }

    /** Mailbox outbox status (count of un-ACKed messages). */
    public function mailboxStatus(): array
    {
        return Http::acceptJson()->get($this->daemonBase().'/mailbox/status')->throw()->json();
    }

    /**
     * Deposits that reached the daemon but are not yet acknowledged; safety net for SSE messages
     * missed while `p2p:listen` was disconnected.
     *
     * @return array<int, array<string, mixed>>
     */
    public function mailboxInbox(?string $app = null, int $limit = 100): array
    {
        $query = array_filter(['app' => $app, 'limit' => $limit], fn ($v) => $v !== null);

        return Http::acceptJson()
            ->get($this->daemonBase().'/mailbox/inbox', $query)
            ->throw()
            ->json('items', []);
    }

    /**
     * Acknowledge deposits so the daemon drops them from the inbox; does not touch the `(app,id)` dedupe.
     *
     * @param  array<int, array{app: string, id: string}>  $items
     */
    public function mailboxAck(array $items): void
    {
        if ($items === []) {
            return;
        }

        Http::acceptJson()
            ->post($this->daemonBase().'/mailbox/ack', ['items' => array_values($items)])
            ->throw();
    }

    public function mailboxDiagnostics(): array
    {
        $status = [];
        try {
            $status = $this->mailboxStatus();
        } catch (Throwable) {
            // daemon may be offline
        }

        $outboxCount = (int) ($status['count'] ?? 0);
        $inboxPending = (int) ($status['inbox_pending'] ?? 0);

        $baseDir = dirname((string) config('p2p.config_path', storage_path('daemons/p2p/config.json')));
        $dirs = [$baseDir.'/mailbox', $baseDir.'/mailbox_inbox'];
        $diskBytes = 0;
        $appDistribution = [];

        foreach ($dirs as $dir) {
            if (! is_dir($dir)) {
                continue;
            }
            foreach (scandir($dir) ?: [] as $file) {
                if (! str_ends_with($file, '.json')) {
                    continue;
                }
                $path = $dir.'/'.$file;
                $diskBytes += (int) @filesize($path);
                $content = @file_get_contents($path);
                if ($content) {
                    $json = json_decode($content, true);
                    $app = $json['app'] ?? $json['wire']['app'] ?? 'unknown';
                    $appDistribution[$app] = ($appDistribution[$app] ?? 0) + 1;
                }
            }
        }

        $total = $outboxCount + $inboxPending;
        $health = $total >= 500 ? 'critical' : ($total >= 100 ? 'warning' : 'healthy');

        return [
            'outbox_count' => $outboxCount,
            'inbox_pending' => $inboxPending,
            'total_pending' => $total,
            'disk_bytes' => $diskBytes,
            'disk_formatted' => $this->formatBytes($diskBytes),
            'app_distribution' => $appDistribution,
            'health' => $health,
            'checked_at' => now()->toISOString(),
        ];
    }

    public function mailboxCompact(?int $maxAgeHours = 72, bool $dryRun = false): array
    {
        $baseDir = dirname((string) config('p2p.config_path', storage_path('daemons/p2p/config.json')));
        $dirs = ['outbox' => $baseDir.'/mailbox', 'inbox' => $baseDir.'/mailbox_inbox'];
        $nowMs = (int) (microtime(true) * 1000);
        $maxAgeMs = ($maxAgeHours ?: 72) * 3600 * 1000;
        $cutoffMs = $nowMs - $maxAgeMs;

        $filesRemoved = 0;
        $bytesFreed = 0;
        $remaining = ['outbox' => 0, 'inbox' => 0];

        foreach ($dirs as $type => $dir) {
            if (! is_dir($dir)) {
                continue;
            }
            foreach (scandir($dir) ?: [] as $file) {
                if (! str_ends_with($file, '.json')) {
                    continue;
                }
                $path = $dir.'/'.$file;
                $size = (int) @filesize($path);
                $content = @file_get_contents($path);
                $shouldEvict = false;

                if ($content) {
                    $json = json_decode($content, true);
                    $expiresAt = (int) ($json['expires_at'] ?? $json['wire']['expires_at'] ?? 0);
                    $receivedAt = (int) ($json['received_at'] ?? $json['wire']['timestamp'] ?? 0);

                    if ($expiresAt > 0 && $expiresAt < $nowMs) {
                        $shouldEvict = true;
                    } elseif ($receivedAt > 0 && $receivedAt < $cutoffMs) {
                        $shouldEvict = true;
                    }
                } else {
                    $shouldEvict = true;
                }

                if ($shouldEvict) {
                    $filesRemoved++;
                    $bytesFreed += $size;
                    if (! $dryRun) {
                        @unlink($path);
                    }
                } else {
                    $remaining[$type]++;
                }
            }
        }

        return [
            'dry_run' => $dryRun,
            'files_removed' => $filesRemoved,
            'bytes_freed' => $bytesFreed,
            'bytes_freed_formatted' => $this->formatBytes($bytesFreed),
            'remaining_outbox' => $remaining['outbox'],
            'remaining_inbox' => $remaining['inbox'],
        ];
    }

    private function formatBytes(int $bytes): string
    {
        if ($bytes < 1024) {
            return $bytes.' B';
        }
        if ($bytes < 1048576) {
            return round($bytes / 1024, 1).' KB';
        }

        return round($bytes / 1048576, 2).' MB';
    }

    /** Subscribe this node to the feed gossip topic; required before feedAppend() reaches other nodes. Idempotent. */
    public function feedSubscribe(string $feedId, array $members = []): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/feed/subscribe', [
                'feed_id' => $feedId,
                'members' => $members,
            ])
            ->throw()
            ->json();
    }

    /** Append one event to the hash-linked feed; payload array becomes base64(json). */
    public function feedAppend(string $feedId, string $app, array $payload, array $refs = []): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/feed/append', [
                'feed_id' => $feedId,
                'app' => $app,
                'payload' => base64_encode(json_encode($payload)),
                'refs' => $refs,
            ])
            ->throw()
            ->json();
    }

    /**
     * Publish to a feed: subscribe first, then append (append alone stores locally and never reaches peers).
     *
     * @param  array  $members  bootstrap endpoint_ids (empty = rely on discovery)
     */
    public function feedPublish(string $feedId, string $app, array $payload, array $refs = [], array $members = []): array
    {
        $this->feedSubscribe($feedId, $members);

        return $this->feedAppend($feedId, $app, $payload, $refs);
    }

    /** Feed inventory: the {event_id, seq, ...} entries this node owns. */
    public function feedInventory(string $feedId): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/feed/inventory', ['feed_id' => $feedId])
            ->throw()
            ->json('events', []);
    }

    /** Fetch one feed event; payload is decoded from base64(json). */
    public function feedGet(string $feedId, string $eventId): array
    {
        $event = Http::acceptJson()
            ->get($this->daemonBase().'/feed/get', ['feed_id' => $feedId, 'event_id' => $eventId])
            ->throw()
            ->json();
        if (isset($event['payload']) && is_string($event['payload'])) {
            $decoded = json_decode((string) base64_decode($event['payload'], true), true);
            $event['payload'] = is_array($decoded) ? $decoded : [];
        }

        return $event;
    }

    /** Feed heads (events without children). */
    public function feedHeads(string $feedId): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/feed/heads', ['feed_id' => $feedId])
            ->throw()
            ->json('heads', []);
    }

    /** Register the doc topic encryption key; best-effort, falls back to plaintext if the peer enc_pubkey is not synced. */
    public function setDocKey(string $topic, string $peer): void
    {
        try {
            Http::acceptJson()->post($this->daemonBase().'/docs/key', ['topic' => $topic, 'peer' => $peer]);
        } catch (Throwable) {
            // non-fatal: the key arrives later
        }
    }

    /** Write one entry to the topic CRDT doc (LWW map); arrays/objects become JSON strings. */
    public function docPut(string $topic, string $key, array|string $value): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/docs/put', [
                'topic' => $topic,
                'key' => $key,
                'value' => is_array($value) ? json_encode($value) : $value,
            ])
            ->throw();
    }

    /**
     * Write many entries with one save and one broadcast (the daemon caps 100 entries per call).
     *
     * @param  array<string, array|string>  $entries  key => value
     */
    public function docPutMany(string $topic, array $entries): void
    {
        foreach (array_chunk($entries, 100, preserve_keys: true) as $chunk) {
            $payload = [];

            foreach ($chunk as $key => $value) {
                $payload[] = ['key' => (string) $key, 'value' => is_array($value) ? json_encode($value) : $value];
            }

            Http::acceptJson()
                ->post($this->daemonBase().'/docs/put_many', ['topic' => $topic, 'entries' => $payload])
                ->throw();
        }
    }

    /** Delete one entry (CRDT tombstone). */
    public function docDelete(string $topic, string $key): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/docs/delete', ['topic' => $topic, 'key' => $key])
            ->throw();
    }

    /**
     * Subscribe to the doc topic and catch up from online members; docPut() does not subscribe. Idempotent.
     *
     * @param  string[]  $members  bootstrap endpoint_ids
     */
    public function docJoin(string $topic, array $members = []): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/docs', ['topic' => $topic, 'members' => array_values($members)])
            ->throw();
    }

    /** All entries of the topic doc as a key => string map. */
    public function docEntries(string $topic): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/docs/entries', ['topic' => $topic])
            ->throw()
            ->json('entries', []);
    }

    /** This node's own `endpoint_id` (`GET /identity`), cached for the process lifetime. */
    public function endpointId(): string
    {
        return self::$endpointIdCache ??= (string) (Http::acceptJson()
            ->get($this->daemonBase().'/identity')
            ->throw()
            ->json('endpoint_id') ?? '');
    }

    private static ?string $endpointIdCache = null;

    /**
     * Send file bytes to `$peer` (`POST /blobs`); the daemon keeps a local copy for later `blobPull()`.
     * Returns `{ok, size, id}` (id = content sha256 hex). Kernel limit 64MB, no resume (`MAX_BLOB` in blob.rs).
     */
    public function blobSend(string $peer, string $path, string $name, string $mime = 'application/octet-stream'): array
    {
        return Http::acceptJson()
            ->withBody((string) file_get_contents($path), $mime)
            ->post($this->daemonBase().'/blobs?'.http_build_query([
                'peer' => $peer,
                'name' => $name,
                'mime' => $mime,
            ]))
            ->throw()
            ->json();
    }

    /**
     * Ensure bytes `$id` exist locally, pulling from `$peer` if needed; the kernel verifies the sha256.
     * `false` = peer reachable but lacks the bytes (404); an unreachable peer (502) throws `RequestException`.
     */
    public function blobPull(string $peer, string $id, int $timeoutSeconds = 60): bool
    {
        // Explicit timeout: the 30s HTTP default would kill large pulls the daemon is still serving.
        $res = Http::acceptJson()
            ->timeout($timeoutSeconds)
            ->post($this->daemonBase().'/blobs/pull?'.http_build_query(['peer' => $peer, 'id' => $id]));

        if ($res->status() === 404) {
            return false;
        }

        $res->throw();

        return (bool) $res->json('ok', false);
    }

    /** Whether bytes `$id` exist in the local daemon blob store (file read, no HTTP). */
    public function blobHas(string $id): bool
    {
        return is_file($this->blobPath($id));
    }

    /** Path of a blob file in the local daemon store; the `{blob_dir}/{sha256}` layout belongs to the kernel. */
    public function blobPath(string $id): string
    {
        return rtrim((string) config('p2p.blob_dir'), '/').'/'.$id;
    }

    /** Pin (or unpin) bytes `$id` against kernel housekeeping; best-effort, a failed pin must not fail publish/fetch. */
    public function blobPin(string $id, bool $pinned = true): bool
    {
        try {
            return (bool) Http::acceptJson()
                ->put($this->daemonBase().'/blobs/'.$id.'/pin', ['pinned' => $pinned])
                ->json('ok', false);
        } catch (Throwable $e) {
            Log::warning('p2p blobPin gagal', ['id' => $id, 'pinned' => $pinned, 'error' => $e->getMessage()]);

            return false;
        }
    }

    /** Currently pinned blobs; `[]` also when the daemon is down, so callers only diff against it. */
    public function blobPins(): array
    {
        try {
            return (array) Http::acceptJson()
                ->get($this->daemonBase().'/blobs/pins')
                ->json('pinned', []);
        } catch (Throwable $e) {
            Log::warning('p2p blobPins gagal', ['error' => $e->getMessage()]);

            return [];
        }
    }

    /**
     * Peers connected right now (`GET /presence/online`), unlike the global directory which only shows past heartbeats.
     *
     * @return string[]
     */
    public function onlinePeers(): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/presence/online')
            ->throw()
            ->json('peers', []);
    }

    /** Called when `locked` changes in lockStore.js; the only signal that the user is at the desktop. */
    public function setPresenceState(string $state): void
    {
        Setting::updateOrCreate(['key' => 'desktop_presence'], [
            'value' => ['state' => $state, 'at' => now()->timestamp],
        ]);
    }

    /** Away = screen locked, or presence signal stale for over 30 minutes (desktops without a PIN). */
    public function isAway(): bool
    {
        $presence = (array) (Setting::where('key', 'desktop_presence')->value('value') ?? []);
        if (($presence['state'] ?? null) === 'locked') {
            return true;
        }
        $at = (int) ($presence['at'] ?? 0);

        return $at === 0 || now()->timestamp - $at > 1800;
    }

    /** Save the presence_url override and rewrite daemon config.json (daemon reloads it each heartbeat tick). */
    public function setPresence(string $url): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $state['presence_url'] = $url;
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    /** Community CA trust list (hex ed25519 pubkeys); Setting is the source of truth and writeDaemonConfig() wins on rewrite. */
    public function trustedCaPubkeys(): array
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['trusted_ca_pubkeys'] ?? null;

        return is_array($override) ? array_values($override) : [];
    }

    public function addTrustedCaPubkey(string $pubkey): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $list = $state['trusted_ca_pubkeys'] ?? [];
        if (! in_array($pubkey, $list, true)) {
            $list[] = $pubkey;
        }
        $state['trusted_ca_pubkeys'] = $list;
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    public function removeTrustedCaPubkey(string $pubkey): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $state['trusted_ca_pubkeys'] = array_values(array_filter(
            $state['trusted_ca_pubkeys'] ?? [],
            fn ($p) => $p !== $pubkey,
        ));
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    /** Local daemon CA status (`GET /ca/status`). */
    public function caStatus(): array
    {
        return Http::acceptJson()->get($this->daemonBase().'/ca/status')->throw()->json();
    }

    /** Issue a membership cert for `memberEndpointId` (`POST /ca/issue`); the first call creates `ca.key`. */
    public function caIssue(string $memberEndpointId): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/ca/issue', ['member_endpoint_id' => $memberEndpointId])
            ->throw()
            ->json();
    }

    /** Local network neighbors from daemon mDNS discovery (`GET /lan/neighbors`). */
    public function lanNeighbors(): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/lan/neighbors')
            ->throw()
            ->json('neighbors', []);
    }

    /** Store our own membership cert from the founder (`POST /ca/import-cert`). */
    public function caImportCert(array $cert): void
    {
        Http::acceptJson()->post($this->daemonBase().'/ca/import-cert', ['cert' => $cert])->throw();
    }

    /** Write storage/daemons/p2p/config.json from the effective relay, presence and CA trust. */
    public function writeDaemonConfig(): void
    {
        $path = (string) config('p2p.config_path');
        $dir = dirname($path);
        if (! is_dir($dir)) {
            @mkdir($dir, 0755, true);
        }
        file_put_contents($path, json_encode(
            [
                'relay_url' => $this->relayUrl(),
                'presence_url' => $this->presenceUrl(),
                // Only the user override: the daemon keeps its self-seeded nickname otherwise.
                'presence_name' => trim((string) (Setting::where('key', 'p2p_nickname')->value('value') ?? '')),
                'trusted_ca_pubkeys' => $this->trustedCaPubkeys(),
            ],
            JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES
        ));
    }
}
