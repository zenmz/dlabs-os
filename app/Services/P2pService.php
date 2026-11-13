<?php

namespace App\Services;

use App\Models\Setting;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Control-plane P2P core (bawaan kernel). Menjembatani Laravel ⇄ daemon p2pd untuk
 * hal yang butuh persistensi/config; messaging & presence realtime tetap langsung
 * browser ⇄ daemon (SSE), Laravel tak di jalur panas.
 *
 * Tanggung jawab: base daemon (1 sumber port), relay/ICE config (swappable mode-1→2),
 * menulis config.json yang dibaca daemon saat start, dan proxy kontak ke store CRDT
 * daemon (kontak sekarang tinggal di dokumen Automerge `contacts.automerge`, bukan
 * lagi tabel SQLite — lihat daemons/p2p/src/crdt.rs).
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
     * `$includeStale` DEFAULT `true` dan itu disengaja. Daemon menyembunyikan kontak yang
     * terbukti mati (ghost pruning, lihat daemons/p2p/src/liveness.rs), tapi penyembunyian
     * itu kebijakan TAMPILAN. Method ini juga dipakai sebagai PREDIKAT KEPUTUSAN — mis.
     * `OrderMessenger::send()` menolak kirim kalau penerima "belum jadi kontak dikenal", dan
     * `ResolvesFeedBootstrapMembers` merakit bootstrap feed dari sini. Kalau default-nya
     * memfilter, penjual yang kebetulan lama offline mendadak "bukan kontak" → mailbox
     * store-and-forward (yang justru dirancang untuk penerima offline) menolak bekerja, dan
     * node dgn direktori kecil bisa jadi pulau permanen. Yang MENYEMBUNYIKAN cuma lapisan
     * tampilan (`P2pController::contacts()`).
     *
     * `$timeoutSeconds` opsional untuk pemanggil yang hanya butuh label tampilan dan lebih
     * baik tanpa nama daripada menunggu daemon yang macet; null = batas bawaan klien HTTP. */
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

    /** Tambah kontak di store CRDT daemon (upsert by endpoint_id) — nama RESMI tetap
     * datang dari `nickname` yang di-broadcast peer itu sendiri lewat sync (lihat
     * daemons/p2p/src/contacts.rs). `$trusted` cuma boleh true dari jalur bukti-fisik
     * (mDNS-neighbor ATAU QR nonce terverifikasi via `$qrNonce`) — bootstrap direktori
     * global/presence-search/manual selalu exist-only (lihat
     * docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §3). */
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

    /** Terbitkan nonce QR trust-binding singkat-umur (2 menit) — dipanggil sisi yang
     * MENAMPILKAN QR (SettingsDialog), dipasangkan endpoint_id sendiri lalu di-encode
     * jadi QR. Sisi yang scan verifikasi nonce ini via P2P (daemons/p2p/src/trust.rs). */
    public function issueTrustQrNonce(): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/trust/qr/issue')
            ->throw()
            ->json();
    }

    /** Cari di direktori kontak (server-side, bisa besar) — dipakai dialog "tambah
     * kontak" blok direktori global, bukan `listContacts()` yang narik semua. */
    public function searchContacts(string $q, int $limit = 20): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/crdt/contacts/search', ['q' => $q, 'limit' => $limit])
            ->throw()
            ->json('contacts', []);
    }

    /** Set/hapus override nama lokal (nickname kita) — aksi terpisah dari addContact. */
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

    /** Daftar endpoint_id kontak "auto-connect" — preferensi LOKAL daemon, BUKAN CRDT
     * (lihat daemons/p2p/src/pins.rs), tak disync ke peer manapun. */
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

    /** ICE server untuk WebRTC (call/screen/voice). Override runtime via Setting, default
     *  config, + entri TURN time-limited (opsional) kalau coturn dikonfigurasi via env. */
    public function iceServers(): array
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['ice'] ?? null;
        $servers = $override ?: (array) config('p2p.ice');

        // TURN opsional untuk symmetric NAT/CGNAT (STUN saja tak cukup). Kredensial
        // TIME-LIMITED skema REST coturn (`use-auth-secret`): username="<expiry>:<label>",
        // credential=base64(HMAC-SHA1(shared-secret, username)). Digenerate server-side per
        // request → short-lived; shared-secret TAK pernah dikirim ke browser. Aktif hanya
        // kalau P2P_TURN_URLS + P2P_TURN_SECRET di-set (opt-in per deploy).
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

    /** Relay iroh efektif: override Setting (mode-2 self-host) atau default config (mode-1). */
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

    // --- presence cache publik (aktif otomatis kalau presence_url terisi) ---

    /** URL presence cache (Redis/Valkey KV self-hosted ADR-218). Override Setting atau default config.
     * Default hardcode mengarah ke self-hosted http://dietnyaman.co.id:8084.
     * Nilai usang ke Cloudflare Worker (presence.dlabs.id) otomatis dibuang dan difallback. */
    public function presenceUrl(): string
    {
        $override = Setting::firstWhere('key', self::RELAY_KEY)->value['presence_url'] ?? null;
        if ($override !== null && (string) $override !== '' && ! str_contains((string) $override, 'presence.dlabs.id')) {
            return (string) $override;
        }

        return (string) config('p2p.presence_url', self::DEFAULT_PRESENCE_URL);
    }

    /** Handle yang di-broadcast (presence + mDNS LAN) — SENGAJA terpisah dari
     * `user_display_name` (nama onboarding, local-only) supaya nama personal tak
     * ter-expose ke presence cache/direktori komunitas.
     *
     * Laravel TAK LAGI meng-generate nickname (dulu lazy `random_int` saat FE buka DChat →
     * telat & bikin boot-race). Nickname sekarang LAHIR di daemon (`prepare_local`, satu
     * titik dengan address). Laravel cuma PEMBACA, urutan sumber:
     *   1. override user (`p2p_nickname`, dari `setPresenceNickname`) — kalau diisi, menang;
     *   2. cermin realtime (`p2p_effective_nickname`) yang di-mirror `p2p:listen` dari SSE
     *      `identity` — sumber normal;
     *   3. cold-start: proses baru banget & cermin belum sinkron → baca sekali `GET /identity`
     *      daemon (on-demand, bukan poll; best-effort).
     *
     * `$timeoutSeconds` opsional membatasi langkah 3 untuk pemanggil yang hanya butuh label
     * tampilan; null = batas bawaan klien HTTP. */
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

    /** Ubah nickname broadcast secara manual (dari DChat Settings). Sesudah tulis config,
     * nudge daemon untuk menyebarkan SEGERA ke peer terhubung (tak nunggu heartbeat 1 jam). */
    public function setPresenceNickname(string $nickname): void
    {
        Setting::updateOrCreate(['key' => 'p2p_nickname'], ['value' => trim($nickname)]);
        $this->writeDaemonConfig();
        $this->refreshDaemonNickname();
    }

    /** Nudge daemon re-baca nickname dari config.json lalu push ke peer terhubung (WS-D).
     * Best-effort — kalau daemon belum siap, heartbeat berikutnya tetap menyebarkannya. */
    public function refreshDaemonNickname(): void
    {
        try {
            Http::acceptJson()->post($this->daemonBase().'/config/nickname/refresh');
        } catch (Throwable) {
            // diam — non-fatal, propagasi tetap terjadi lewat tick heartbeat/maintenance.
        }
    }

    // --- pengirim generik buta-domain (kernel P2P) --------------------------
    // Kernel tak kenal semantik app/payload — Laravel/plugin yang menaruh arti.
    // Method di bawah cuma pembungkus tipis HTTP ke daemon; app string + payload
    // opaque ditentukan pemanggil (mis. widget/plugin lewat ctx.p2p.mailbox / feed / doc).

    /** Kirim satu pesan mailbox (1:1, terenkripsi ECDH di daemon). `payload` array
     * akan di-json_encode jadi string opaque; string dikirim apa adanya. */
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
     * Titipan yang SUDAH mendarat di daemon tapi belum diakui lapisan ini.
     *
     * SSE `/events` adalah bus broadcast tanpa ingatan: pesan yang datang saat `p2p:listen`
     * belum tersambung (proses OS terpisah — jendelanya bisa berdetik-detik) dipancarkan ke
     * nol pendengar, sementara dedupe daemon terlanjur menolak kiriman ulangnya. Inbox ini
     * jaring pengamannya, dan `p2p:listen` yang menguras.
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
     * Akui titipan sudah diproses → daemon membuangnya dari inbox. TIDAK menyentuh dedupe
     * `(app,id)` daemon, jadi ini bukan pintu untuk memutar ulang pesan lama.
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
            // Daemon mungkin offline saat inspeksi statis disk.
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
     * Daftarkan node ini ke topic gossip feed_id (`ensure_subscribed`, mode
     * `AppendFeed`) — TANPA ini, `feedAppend()` cuma menyimpan lokal & node lain
     * TAK PERNAH menerimanya via mesh (append tak otomatis subscribe, lihat
     * `daemons/p2p/src/feed.rs::feed_append`). WAJIB dipanggil minimal sekali per
     * sisi (publisher SEBELUM/SESUDAH append biar bisa melayani sync balik,
     * subscriber sebelum catch-up) — idempoten, aman dipanggil berulang.
     * `$members` opsional: endpoint_id bootstrap kalau tahu peer yang sudah
     * subscribe (kosong = andalkan discovery/kontak yang ada).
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
     * `{ok, event_id, seq}` dari kernel (seq turunan refs/heads). */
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
     * Terbitkan ke feed: subscribe dulu, baru append.
     *
     * Ini bukan gula sintaksis. `feedAppend()` tanpa `feedSubscribe()` menyimpan
     * event ke penyimpanan lokal dan SELESAI — node lain tak pernah menerimanya,
     * dan penerbitnya sendiri tak melayani sync balik. Kelas bug itu pernah
     * benar-benar terjadi dan hanya tersingkap saat uji dua node nyata: cert &
     * katalog diterbitkan dengan sukses, tapi pembeli tak pernah melihat apa pun
     * (lihat docs/00-reference/60-licensing/README.md §"UJI LINTAS-HOST P2P NYATA" temuan 2).
     *
     * Semua pemanggil `feedAppend()` yang ada sekarang sudah subscribe lebih
     * dulu; helper ini untuk penerbit BERIKUTNYA, supaya urutannya tak perlu
     * diingat ulang oleh orang yang belum pernah kena bugnya.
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

    /** Daftarkan kunci enkripsi topik doc (WS-E-P1). 1:1: $peer (daemon derive ECDH dari
     * enc_pubkey peer). Best-effort — kalau enc_pubkey peer belum ter-sync, daemon tolak &
     * fold jatuh ke plaintext (marker per-value tetap konsisten). */
    public function setDocKey(string $topic, string $peer): void
    {
        try {
            Http::acceptJson()->post($this->daemonBase().'/docs/key', ['topic' => $topic, 'peer' => $peer]);
        } catch (Throwable) {
            // diam — non-fatal, kunci menyusul saat FE buka percakapan / enc_pubkey ter-sync.
        }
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
     * Tulis banyak entri sekaligus: SATU simpan + SATU broadcast. Wire doc adalah snapshot
     * penuh per tulis, jadi N panggilan `docPut()` berarti N serialisasi dokumen yang tiap
     * kali makin besar — kuadratik terhadap N. Daemon membatasi 100 entri per panggilan.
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
     * Berlangganan topic doc + catch-up ke anggota yang sudah online. TANPA ini tulisan
     * cuma mendarat di disk lokal dan tak pernah menyeberang — `docPut()` tak otomatis
     * subscribe. Idempoten. `$members` = endpoint_id bootstrap untuk catch-up.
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
     * — identitas daemon tak berubah tanpa restart, dan pemanggil di jalur panas
     * (mis. iklan mirror) tak perlu satu HTTP call tiap kali.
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
     * Kirim byte file ke `$peer` (`POST /blobs`). Daemon streaming per-chunk lewat
     * ALPN blob, menunggu ack, lalu MENYIMPAN SALINAN LOKAL di pengirim — salinan
     * itulah yang nanti bisa ditarik `blobPull()` oleh penerima yang saat itu
     * offline. Return `{ok, size, id}` (`id` = sha256 hex konten).
     *
     * Batas kernel: 64MB per file (`MAX_BLOB` di daemons/p2p/src/blob.rs) dan tak
     * ada resume — transfer putus berarti ulang dari awal.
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
     * Pastikan byte `$id` ada lokal; kalau belum, TARIK dari `$peer` yang memilikinya
     * (`POST /blobs/pull`). Kernel yang memverifikasi sha256 konten == `$id` sebelum
     * menyimpan — byte yang tak cocok dibuang, jadi pemanggil tak pernah menerima
     * konten yang hash-nya salah (verifikasi domain tetap perlu, lihat
     * verifier artefak di paket DMarket).
     *
     * `false` = peer terjangkau tapi tak punya byte itu (404). Peer tak terjangkau
     * (502) melempar `RequestException` — dua hal berbeda, jangan disamakan jadi
     * "gagal": yang satu berarti cari mirror lain, yang satu berarti coba lagi nanti.
     */
    public function blobPull(string $peer, string $id, int $timeoutSeconds = 60): bool
    {
        // Batasnya WAJIB eksplisit. Default klien HTTP Laravel 30 detik berlaku untuk
        // SELURUH request, sementara daemon memberi 30 detik per operasi baca untuk
        // berkas sampai 64 MB — jadi diam-diam setiap tarikan besar mati di sisi kita
        // dan terbaca sebagai "peer tak terjangkau". Pemanggil yang tahu berapa besar
        // byte-nya (mis. artifact paket) menaikkan angka ini sendiri.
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
     * Path file blob di store daemon lokal. Layout `{blob_dir}/{sha256}` adalah
     * milik kernel (`incoming_dir`, daemons/p2p/src/blob.rs) — SATU-SATUNYA tempat
     * PHP boleh mengasumsikannya ada di sini, supaya perubahan kernel cukup diikuti
     * di satu titik (+ `config('p2p.blob_dir')`).
     */
    public function blobPath(string $id): string
    {
        return rtrim((string) config('p2p.blob_dir'), '/').'/'.$id;
    }

    /**
     * Sematkan (atau lepas) byte `$id` supaya housekeeping kernel tak menyapunya.
     *
     * Sejak kernel punya kuota+TTL+LRU untuk `incoming/`, byte yang kita ANDALKAN harus
     * dinyatakan begitu — kernel tak bisa menebaknya sendiri: value doc CRDT DChat terenkripsi
     * dan `topic_keys` tak dipersist, jadi mark-and-sweep atas referensi mustahil di sana.
     * Yang wajib dipin: artifact rilis yang kita terbitkan/iklankan sbg mirror, dan bukti bayar
     * order. Lampiran chat TIDAK perlu — byte kiriman kita sendiri sudah kebal (asal-lokal),
     * dan lampiran kiriman orang memang boleh menyusut, sudah ada jalur tarik-ulangnya.
     *
     * SENGAJA best-effort: memasang pin tak boleh menggagalkan publish/fetch. Melepas pin tak
     * menghapus byte — ia cuma kembali jadi kandidat sapu.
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

    /** Daftar blob yang sedang tersemat di daemon. `[]` juga saat daemon mati — pemanggilnya
     *  (`p2p:blob-pins:sync`) memakainya untuk diff, dan diff terhadap daftar kosong cuma
     *  berarti "pasang ulang semuanya", bukan "cabut semuanya". */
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
     * Peer yang BENAR-BENAR tersambung sekarang (`GET /presence/online`, union
     * refcount lintas topic di daemon). Berbeda dari direktori presence global yang
     * cuma menandakan sebuah node pernah heartbeat — di sini koneksinya nyata.
     *
     * Dipakai pencarian fan-out marketplace supaya query tak dihamburkan ke peer
     * yang sedang mati.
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

    /** Dipanggil `LockController::updatePresence()` tiap kali `locked` di lockStore.js
     * berubah — satu-satunya sinyal "user sedang di depan desktop" yang kita punya. */
    public function setPresenceState(string $state): void
    {
        Setting::updateOrCreate(['key' => 'desktop_presence'], [
            'value' => ['state' => $state, 'at' => now()->timestamp],
        ]);
    }

    /** "Away" = layar terkunci, ATAU sinyal presence basi >30 menit (fallback utk
     * desktop yang PIN-nya tak pernah aktif, jadi tak pernah eksplisit lock/unlock —
     * tetap perlu sinyal supaya proxy tak selamanya nganggap "hadir"). Dipakai gating
     * `HandleDelegateProxyReply` — lihat plan protokol human/AI. */
    public function isAway(): bool
    {
        $presence = (array) (Setting::where('key', 'desktop_presence')->value('value') ?? []);
        if (($presence['state'] ?? null) === 'locked') {
            return true;
        }
        $at = (int) ($presence['at'] ?? 0);

        return $at === 0 || now()->timestamp - $at > 1800;
    }

    /** Simpan override presence_url + tulis config.json daemon. Berlaku tanpa restart
     * (daemon reload config.json tiap tick heartbeat). */
    public function setPresence(string $url): void
    {
        $state = Setting::firstWhere('key', self::RELAY_KEY)->value ?? [];
        $state['presence_url'] = $url;
        Setting::updateOrCreate(['key' => self::RELAY_KEY], ['value' => $state]);
        $this->writeDaemonConfig();
    }

    // --- CA komunitas (Fase B/B0) -----------------------------------------

    /** Trust list CA komunitas (hex pubkey ed25519) — bisa >1 (satu desktop ikut >1
     * komunitas). Sumber kebenaran ADA DI SINI (Setting), bukan config.json daemon —
     * daemon-nya sendiri punya endpoint `/ca/trust` yang menulis langsung ke
     * config.json sbg escape hatch (pola sama relay_url via daemon `/config`), tapi
     * `writeDaemonConfig()` di sini SELALU menang di full-rewrite berikutnya. */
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

    /** Status CA daemon lokal — proxy `GET /ca/status` (founder? py cert sendiri?). */
    public function caStatus(): array
    {
        return Http::acceptJson()->get($this->daemonBase().'/ca/status')->throw()->json();
    }

    /** Terbitkan membership cert utk `memberEndpointId` — proxy `POST /ca/issue`.
     * Panggilan PERTAMA di mesin ini otomatis bikin `ca.key` (mesin ini jadi founder). */
    public function caIssue(string $memberEndpointId): array
    {
        return Http::acceptJson()
            ->post($this->daemonBase().'/ca/issue', ['member_endpoint_id' => $memberEndpointId])
            ->throw()
            ->json();
    }

    /** Ambil daftar tetangga jaringan lokal dari penemuan mDNS daemon (GET /lan/neighbors). */
    public function lanNeighbors(): array
    {
        return Http::acceptJson()
            ->get($this->daemonBase().'/lan/neighbors')
            ->throw()
            ->json('neighbors', []);
    }

    /** Simpan membership cert milik sendiri (dari founder, kanal lain) — proxy
     * `POST /ca/import-cert`. */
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
                // HANYA override user (`p2p_nickname`) — kosong kalau tak ada override, supaya
                // daemon mempertahankan nickname self-seed miliknya (sumber kebenaran). JANGAN
                // pakai presenceNickname() di sini: itu bisa mengembalikan cermin/daemon value
                // & jadinya menulis balik seolah override.
                'presence_name' => trim((string) (Setting::where('key', 'p2p_nickname')->value('value') ?? '')),
                'trusted_ca_pubkeys' => $this->trustedCaPubkeys(),
            ],
            JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES
        ));
    }
}
