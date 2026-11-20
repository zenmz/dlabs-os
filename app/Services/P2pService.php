<?php

namespace App\Services;

use App\Models\Setting;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Control-plane P2P core. Menjembatani Laravel ⇄ daemon p2pd untuk hal yang butuh
 * persistensi/config; messaging & presence realtime langsung browser ⇄ daemon (SSE).
 *
 * Tanggung jawab: base daemon (satu sumber port), relay/ICE config, menulis config.json
 * yang dibaca daemon, dan proxy kontak ke store CRDT daemon.
 */
class P2pService
{
    private const RELAY_KEY = 'p2p_config';
    public const DEFAULT_PRESENCE_URL = 'http://dietnyaman.co.id:8084';

    public function daemonBase(): string
    {
        return rtrim((string) config('p2p.daemon_base'), '/');
    }

    /** Base daemon utk dikirim ke browser (lihat catatan config/p2p.php) — biasanya
     * sama dgn daemonBase(), beda kalau Laravel & browser lihat daemon lewat alamat
     * berbeda (mis. Docker port-mapping). */
    public function publicDaemonBase(): string
    {
        return rtrim((string) config('p2p.daemon_base_public'), '/');
    }

    // --- kontak (proxy ke store CRDT daemon) -----------------------------

    /** Daftar kontak mentah dari dokumen CRDT daemon. Array of
     * {endpoint_id,nickname,local_name,enc_pubkey,trusted,updated_at,stale,last_ok,
     * first_seen,fail_streak} — resolusi nama tampilan (local_name→nickname→endpoint_id)
     * dilakukan FE, bukan di sini.
     *
     * `$includeStale` default `true`: method ini juga dipakai sebagai predikat keputusan
     * (`OrderMessenger::send()`, `ResolvesFeedBootstrapMembers`), jadi kontak yang disembunyikan
     * daemon karena dianggap mati (liveness.rs) tetap harus terhitung. Penyembunyian
     * hanya urusan tampilan (`P2pController::contacts()`).
     *
     * `$timeoutSeconds` opsional untuk pemanggil yang hanya butuh label tampilan;
     * null = batas bawaan klien HTTP. */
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

    /** Tambah kontak di store CRDT daemon (upsert by endpoint_id). Nama resmi datang dari
     * `nickname` yang di-broadcast peer itu sendiri lewat sync. `$trusted` hanya boleh true
     * dari bukti fisik (mDNS-neighbor atau QR nonce terverifikasi via `$qrNonce`); kontak
     * dari direktori global, presence-search, atau input manual selalu exist-only. */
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

    /** Terbitkan nonce QR trust-binding berumur 2 menit. Dipanggil sisi yang menampilkan QR;
     * sisi yang scan memverifikasi nonce ini lewat P2P (trust.rs). */
    public function issueTrustQrNonce(): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/trust/qr/issue')
            ->throw()
            ->json();
    }

    /** Cari di direktori kontak di sisi daemon (direktorinya bisa besar), berbeda dari
     * `listContacts()` yang mengambil semua. */
    public function searchContacts(string $q, int $limit = 20): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/crdt/contacts/search', ['q' => $q, 'limit' => $limit])
            ->throw()
            ->json('contacts', []);
    }

    /** Set/hapus override nama lokal untuk kontak (terpisah dari addContact). */
    public function setLocalName(string $endpointId, ?string $localName): void
    {
        Http::acceptJson()
            ->put($this->daemonBase().'/crdt/contacts/'.$endpointId.'/local-name', [
                'local_name' => $localName,
            ])
            ->throw();
    }

    /** Hapus kontak dari store CRDT daemon. */
    public function removeContact(string $endpointId): void
    {
        Http::acceptJson()
            ->delete($this->daemonBase().'/crdt/contacts/'.$endpointId)
            ->throw();
    }

    /** Cek apakah suatu endpoint_id terdaftar dalam direktori kontak daemon. */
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

    /** Daftar endpoint_id kontak "auto-connect". Preferensi lokal daemon (pins.rs), bukan
     * CRDT, jadi tidak disync ke peer. */
    public function listPins(): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/pins')
            ->throw()
            ->json('pinned', []);
    }

    /** Set/lepas status auto-connect 1 kontak. */
    public function setPin(string $endpointId, bool $pinned): void
    {
        Http::acceptJson()
            ->put($this->daemonBase().'/pins/'.$endpointId, ['pinned' => $pinned])
            ->throw();
    }

    /** ICE server untuk WebRTC (call/screen/voice): override Setting, kalau kosong default
     *  config, ditambah entri TURN kalau coturn dikonfigurasi lewat env. */
    public function iceServers(): array
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['ice'] ?? null;
        $servers = $override ?: (array) config('p2p.ice');

        // TURN untuk symmetric NAT/CGNAT, aktif kalau P2P_TURN_URLS dan P2P_TURN_SECRET di-set.
        // Kredensial skema REST coturn (`use-auth-secret`): username="<expiry>:<label>",
        // credential=base64(HMAC-SHA1(secret, username)). Dibuat per request; secret tidak
        // pernah dikirim ke browser.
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

    /** Relay iroh efektif: override Setting (self-host) atau default config. */
    public function relayUrl(): string
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['relay_url'] ?? null;

        return $override !== null ? (string) $override : (string) config('p2p.relay_url');
    }

    /** Simpan relay override + tulis config.json daemon. Daemon apply saat restart. */
    public function setRelayUrl(string $url): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $state['relay_url'] = $url;
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    // --- presence cache publik (aktif kalau presence_url terisi) ---

    /** URL presence cache (KV self-hosted, ADR-218): override Setting, kalau kosong default
     * config. Override yang menunjuk host `presence.dlabs.id` diabaikan. */
    public function presenceUrl(): string
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['presence_url'] ?? null;
        if ($override !== null && (string) $override !== '' && ! str_contains((string) $override, 'presence.dlabs.id')) {
            return (string) $override;
        }

        return (string) config('p2p.presence_url', self::DEFAULT_PRESENCE_URL);
    }

    /** Handle yang di-broadcast (presence + mDNS LAN). Sengaja terpisah dari
     * `user_display_name` (nama onboarding, local-only) supaya nama personal tidak
     * terbuka ke presence cache atau direktori komunitas.
     *
     * Nickname dibuat daemon; Laravel hanya membaca, urutan sumber:
     *   1. override user (`p2p_nickname`, dari `setPresenceNickname`), menang kalau diisi;
     *   2. cermin realtime (`p2p_effective_nickname`) yang diisi `p2p:listen` dari SSE
     *      `identity`;
     *   3. cold-start saat cermin belum ada: baca sekali `GET /identity` daemon (best-effort).
     *
     * `$timeoutSeconds` opsional membatasi langkah 3; null = batas bawaan klien HTTP. */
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

    /** Ubah nickname broadcast secara manual. Sesudah config ditulis, daemon di-nudge supaya
     * langsung menyebarkannya ke peer terhubung tanpa menunggu heartbeat. */
    public function setPresenceNickname(string $nickname): void
    {
        Setting::updateOrCreate(['key' => 'p2p_nickname'], ['value' => trim($nickname)]);
        $this->writeDaemonConfig();
        $this->refreshDaemonNickname();
    }

    /** Nudge daemon membaca ulang nickname dari config.json lalu push ke peer terhubung.
     * Best-effort: kalau daemon belum siap, heartbeat berikutnya yang menyebarkannya. */
    public function refreshDaemonNickname(): void
    {
        try {
            Http::acceptJson()->post($this->daemonBase().'/config/nickname/refresh');
        } catch (Throwable) {
            // Non-fatal: heartbeat berikutnya tetap menyebarkan nickname.
        }
    }

    // --- pengirim generik buta-domain (kernel P2P) --------------------------
    // Kernel tidak mengenal semantik app/payload; pembungkus HTTP tipis ke daemon.
    // String app dan payload opaque ditentukan pemanggil.

    /** Kirim satu pesan mailbox (1:1, terenkripsi ECDH di daemon). `payload` array
     * di-json_encode jadi string opaque; string dikirim apa adanya. */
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

    /** Status outbox mailbox (jumlah pesan belum ter-ACK). */
    public function mailboxStatus(): array
    {
        return Http::acceptJson()->get($this->daemonBase().'/mailbox/status')->throw()->json();
    }

    /**
     * Pesan yang sudah masuk ke daemon tapi belum diakui lapisan ini.
     *
     * SSE `/events` adalah bus broadcast tanpa ingatan: pesan yang datang saat `p2p:listen`
     * belum tersambung tidak sampai ke siapa pun, dan dedupe daemon menolak kiriman ulangnya.
     * Inbox ini jaring pengamannya; `p2p:listen` yang menguras.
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
     * Akui pesan sudah diproses, lalu daemon membuangnya dari inbox. Dedupe `(app,id)`
     * daemon tidak disentuh, jadi pesan lama tidak bisa diputar ulang dari sini.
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
            // Daemon boleh offline: hitungan disk tetap bisa dibuat.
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

    /**
     * Daftarkan node ini ke topic gossip feed_id (`ensure_subscribed`, mode `AppendFeed`).
     * Tanpa ini `feedAppend()` hanya menyimpan lokal dan node lain tidak menerimanya
     * (`feed_append` di feed.rs tidak subscribe otomatis). Perlu dipanggil sekali per sisi:
     * publisher sebelum atau sesudah append supaya bisa melayani sync balik, subscriber
     * sebelum catch-up. Idempoten.
     * `$members` opsional: endpoint_id bootstrap (kosong = andalkan discovery/kontak).
     */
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

    /** Append satu event ke feed hash-linked. Payload array → base64(json). Return
     * `{ok, event_id, seq}` dari kernel. */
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
     * Terbitkan ke feed: subscribe dulu, baru append. `feedAppend()` tanpa
     * `feedSubscribe()` hanya menyimpan event lokal; node lain tidak menerimanya dan
     * penerbit tidak melayani sync balik.
     *
     * @param  array  $members  endpoint_id bootstrap (kosong = andalkan discovery)
     */
    public function feedPublish(string $feedId, string $app, array $payload, array $refs = [], array $members = []): array
    {
        $this->feedSubscribe($feedId, $members);

        return $this->feedAppend($feedId, $app, $payload, $refs);
    }

    /** Inventory feed = daftar {event_id, seq, ...} yang dimiliki node ini. */
    public function feedInventory(string $feedId): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/feed/inventory', ['feed_id' => $feedId])
            ->throw()
            ->json('events', []);
    }

    /** Ambil satu event feed; payload di-decode balik dari base64(json) jadi array. */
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

    /** Heads (event tanpa anak) feed — frontier untuk refs append berikutnya. */
    public function feedHeads(string $feedId): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/feed/heads', ['feed_id' => $feedId])
            ->throw()
            ->json('heads', []);
    }

    /** Daftarkan kunci enkripsi topik doc untuk $peer (1:1; daemon menurunkan ECDH dari
     * enc_pubkey peer). Best-effort: kalau enc_pubkey peer belum ter-sync, daemon menolak
     * dan fold jatuh ke plaintext. */
    public function setDocKey(string $topic, string $peer): void
    {
        try {
            Http::acceptJson()->post($this->daemonBase().'/docs/key', ['topic' => $topic, 'peer' => $peer]);
        } catch (Throwable) {
            // Non-fatal: kunci didaftarkan lagi saat percakapan dibuka atau enc_pubkey ter-sync.
        }
    }

    /** Daftarkan kunci simetris (64 hex) untuk topik. Kegagalan dilempar karena tulisan
     * sesudahnya tanpa kunci jadi plaintext. */
    public function setDocKeyHex(string $topic, string $keyHex): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/docs/key', ['topic' => $topic, 'key_hex' => $keyHex])
            ->throw();
    }

    /** Tulis satu entri ke dokumen CRDT (LWW map) topik. Array/objek → json string. */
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
     * Tulis banyak entri sekaligus: satu simpan dan satu broadcast. Wire doc adalah snapshot
     * penuh per tulis, jadi N panggilan `docPut()` berbiaya kuadratik. Daemon membatasi
     * 100 entri per panggilan, makanya di-chunk.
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

    /** Hapus satu entri (tombstone CRDT) — bukan menulis penanda "dihapus" di value. */
    public function docDelete(string $topic, string $key): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/docs/delete', ['topic' => $topic, 'key' => $key])
            ->throw();
    }

    /**
     * Berlangganan topic doc + catch-up ke anggota yang sudah online. Tanpa ini tulisan
     * hanya tersimpan lokal, karena `docPut()` tidak subscribe otomatis. Idempoten.
     * `$members` = endpoint_id bootstrap untuk catch-up.
     *
     * @param  string[]  $members
     */
    public function docJoin(string $topic, array $members = []): void
    {
        Http::acceptJson()
            ->post($this->daemonBase().'/docs', ['topic' => $topic, 'members' => array_values($members)])
            ->throw();
    }

    /** Semua entri dokumen topik sebagai map key→value(string). */
    public function docEntries(string $topic): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/docs/entries', ['topic' => $topic])
            ->throw()
            ->json('entries', []);
    }

    /**
     * `endpoint_id` node ini sendiri (`GET /identity`). Di-cache selama proses hidup
     * karena identitas daemon tidak berubah tanpa restart.
     */
    public function endpointId(): string
    {
        return self::$endpointIdCache ??= (string) (Http::acceptJson()
            ->get($this->daemonBase().'/identity')
            ->throw()
            ->json('endpoint_id') ?? '');
    }

    private static ?string $endpointIdCache = null;

    // --- blob (transfer file opaque 1:1) -------------------------------------

    /**
     * Kirim byte file ke `$peer` (`POST /blobs`). Daemon streaming per-chunk lewat ALPN
     * blob, menunggu ack, lalu menyimpan salinan lokal di pengirim; salinan itu yang
     * ditarik `blobPull()` oleh penerima yang tadinya offline. Return `{ok, size, id}`
     * (`id` = sha256 hex konten).
     *
     * Batas kernel 64MB per file (`MAX_BLOB` di blob.rs), tanpa resume.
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
     * Pastikan byte `$id` ada lokal; kalau belum, tarik dari `$peer` (`POST /blobs/pull`).
     * Kernel memverifikasi sha256 konten == `$id` sebelum menyimpan dan membuang byte yang
     * tidak cocok. Verifikasi domain tetap tugas pemanggil.
     *
     * `false` = peer terjangkau tapi tidak punya byte itu (404). Peer tak terjangkau (502)
     * melempar `RequestException`: yang pertama berarti cari mirror lain, yang kedua
     * berarti coba lagi nanti.
     */
    public function blobPull(string $peer, string $id, int $timeoutSeconds = 60): bool
    {
        // Timeout eksplisit: default 30 detik klien HTTP berlaku untuk seluruh request,
        // padahal file sampai 64 MB bisa lebih lama. Pemanggil yang tahu ukurannya
        // menaikkan angka ini.
        $res = Http::acceptJson()
            ->timeout($timeoutSeconds)
            ->post($this->daemonBase().'/blobs/pull?'.http_build_query(['peer' => $peer, 'id' => $id]));

        if ($res->status() === 404) {
            return false;
        }

        $res->throw();

        return (bool) $res->json('ok', false);
    }

    /** Byte `$id` sudah ada di blob store daemon lokal? (baca file, tanpa HTTP) */
    public function blobHas(string $id): bool
    {
        return is_file($this->blobPath($id));
    }

    /**
     * Path file blob di store daemon lokal. Layout `{blob_dir}/{sha256}` milik kernel
     * (`incoming_dir` di blob.rs); hanya method ini yang boleh mengasumsikannya.
     */
    public function blobPath(string $id): string
    {
        return rtrim((string) config('p2p.blob_dir'), '/').'/'.$id;
    }

    /**
     * Sematkan (atau lepas) byte `$id` supaya housekeeping kernel (kuota, TTL, LRU untuk
     * `incoming/`) tidak menyapunya. Kernel tidak bisa tahu byte mana yang diandalkan:
     * value doc CRDT terenkripsi dan `topic_keys` tidak dipersist. Yang perlu dipin:
     * artifact rilis yang diterbitkan atau diiklankan sebagai mirror, dan bukti bayar order.
     * Lampiran chat tidak perlu: byte kiriman sendiri sudah kebal, lampiran dari orang lain
     * bisa ditarik ulang.
     *
     * Best-effort: gagal memasang pin tidak boleh menggagalkan publish/fetch. Melepas pin
     * tidak menghapus byte, hanya membuatnya jadi kandidat sapu lagi.
     */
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

    /** Daftar blob yang sedang tersemat di daemon; `[]` juga saat daemon mati. Pemanggilnya
     *  (`p2p:blob-pins:sync`) mendiff daftar ini, dan daftar kosong hanya berarti
     *  "pasang ulang semuanya". */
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
     * Peer yang tersambung sekarang (`GET /presence/online`, union refcount lintas topic
     * di daemon). Berbeda dari direktori presence global yang hanya menandakan node
     * pernah heartbeat.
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

    // --- presence "away" (core, dipakai lintas fitur) ------------------------

    /** Dipanggil `LockController::updatePresence()` tiap status kunci layar berubah;
     * satu-satunya sinyal "user sedang di depan desktop". */
    public function setPresenceState(string $state): void
    {
        Setting::updateOrCreate(['key' => 'desktop_presence'], [
            'value' => ['state' => $state, 'at' => now()->timestamp],
        ]);
    }

    /** "Away" = layar terkunci, atau sinyal presence basi lebih dari 30 menit (untuk desktop
     * tanpa PIN yang tidak pernah lock/unlock eksplisit). */
    public function isAway(): bool
    {
        $presence = (array) (Setting::where('key', 'desktop_presence')->value('value') ?? []);
        if (($presence['state'] ?? null) === 'locked') {
            return true;
        }
        $at = (int) ($presence['at'] ?? 0);

        return $at === 0 || now()->timestamp - $at > 1800;
    }

    /** Simpan override presence_url + tulis config.json daemon. Berlaku tanpa restart:
     * daemon membaca ulang config.json tiap heartbeat. */
    public function setPresence(string $url): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $state['presence_url'] = $url;
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    // --- CA komunitas -----------------------------------------------------

    /** Trust list CA komunitas (hex pubkey ed25519); bisa lebih dari satu. Sumber
     * kebenarannya Setting, bukan config.json daemon: endpoint daemon `/ca/trust` menulis
     * langsung ke config.json, tapi `writeDaemonConfig()` menimpanya di rewrite berikutnya. */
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

    /** Status CA daemon lokal (proxy `GET /ca/status`): apakah founder, apakah punya cert sendiri. */
    public function caStatus(): array
    {
        return Http::acceptJson()->get($this->daemonBase().'/ca/status')->throw()->json();
    }

    /** Terbitkan membership cert untuk `memberEndpointId` (proxy `POST /ca/issue`).
     * Panggilan pertama di mesin ini membuat `ca.key`, jadi mesin ini menjadi founder. */
    public function caIssue(string $memberEndpointId): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/ca/issue', ['member_endpoint_id' => $memberEndpointId])
            ->throw()
            ->json();
    }

    /** Daftar tetangga jaringan lokal dari penemuan mDNS daemon (`GET /lan/neighbors`). */
    public function lanNeighbors(): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/lan/neighbors')
            ->throw()
            ->json('neighbors', []);
    }

    /** Simpan membership cert milik sendiri yang diterima dari founder lewat kanal lain
     * (proxy `POST /ca/import-cert`). */
    public function caImportCert(array $cert): void
    {
        Http::acceptJson()->post($this->daemonBase().'/ca/import-cert', ['cert' => $cert])->throw();
    }

    /** Tulis storage/daemons/p2p/config.json dari relay + presence + trust CA efektif. */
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
                // Hanya override user (`p2p_nickname`); kosong kalau tidak ada, supaya daemon
                // memakai nickname miliknya. Jangan pakai presenceNickname(): nilai cermin/daemon
                // akan tertulis balik seolah override.
                'presence_name' => trim((string) (Setting::where('key', 'p2p_nickname')->value('value') ?? '')),
                'trusted_ca_pubkeys' => $this->trustedCaPubkeys(),
            ],
            JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES
        ));
    }
}
