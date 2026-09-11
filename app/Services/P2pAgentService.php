<?php

namespace App\Services;

use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Str;

/**
 * Jembatan jalur AI↔AI: kirim pertanyaan ke asisten AI node kontak lain lewat mailbox
 * generik kernel P2P (app `dagent`, msg_type `query`/`reply` — kernel buta arti,
 * semantik ada di sini), lalu tunggu jawabannya. Korelasi request/response dijembatani
 * `Cache` (bukan DB — umur data ini pendek, cukup selama satu tunggu-jawaban) yang diisi
 * listener `App\Listeners\CaptureAgentReply` saat mailbox `dagent`/`reply` masuk lewat
 * `p2p:listen`.
 */
class P2pAgentService
{
    public function __construct(private P2pService $p2p) {}

    /** Cari kontak by nama (nama broadcast atau local_name override) atau endpoint_id
     * langsung. Cocok pertama menang — cukup untuk MVP satu kata kunci ("Rifan"). */
    public function resolveContact(string $nameOrId): ?array
    {
        $needle = Str::lower(trim($nameOrId));
        if ($needle === '') {
            return null;
        }

        $contacts = $this->p2p->listContacts();
        foreach ($contacts as $c) {
            if (($c['endpoint_id'] ?? '') === $nameOrId) {
                return $c;
            }
        }
        foreach ($contacts as $c) {
            // `name` daemon sudah resolve local_name override vs self_name (lihat
            // `ContactRecord::display_name()`), jadi cukup cocokkan field ini saja.
            $name = Str::lower((string) ($c['name'] ?? ''));
            if ($name !== '' && str_contains($name, $needle)) {
                return $c;
            }
        }

        return null;
    }

    /** Kirim query via mailbox (app `dagent`, type `query`), balik `{id}` untuk korelasi
     * jawaban — pengiriman non-blocking, jawaban ditunggu terpisah di `waitForReply()`. */
    public function ask(string $peerEndpointId, string $question): array
    {
        $self = $this->selfId();
        $id = $self.':'.(int) (microtime(true) * 1000);
        $this->p2p->mailboxSend($peerEndpointId, 'dagent', 'query', $id, [
            'question' => $question,
            'from' => $self,
        ]);

        return ['id' => $id];
    }

    /** Poll `Cache` (diisi `CaptureAgentReply`) sampai jawaban `id` ini masuk atau timeout. */
    public function waitForReply(string $id, int $timeoutSec = 25): ?string
    {
        $key = self::replyCacheKey($id);
        $deadline = microtime(true) + $timeoutSec;

        while (microtime(true) < $deadline) {
            $answer = Cache::get($key);
            if ($answer !== null) {
                Cache::forget($key);

                return (string) $answer;
            }
            usleep(500_000);
        }

        return null;
    }

    /** Balas query dari `$asker` via mailbox (app `dagent`, type `reply`) — `$inReplyTo`
     * = id query asli supaya sisi penanya bisa mencocokkan di `waitForReply()`. */
    public function respondTo(string $asker, string $inReplyTo, string $answer): void
    {
        $id = $this->selfId().':'.(int) (microtime(true) * 1000);
        $this->p2p->mailboxSend($asker, 'dagent', 'reply', $id, [
            'in_reply_to' => $inReplyTo,
            'answer' => $answer,
        ]);
    }

    public static function replyCacheKey(string $id): string
    {
        return 'p2p-agent-reply:'.$id;
    }

    // Static: proses `p2p:listen`/tool-call singkat — identitas daemon tak berubah
    // selama proses hidup, cache 1 HTTP call ke `/identity`.
    private static ?string $selfIdCache = null;

    private function selfId(): string
    {
        if (self::$selfIdCache === null) {
            self::$selfIdCache = (string) (Http::acceptJson()
                ->get($this->p2p->daemonBase().'/identity')
                ->json('endpoint_id') ?? '');
        }

        return self::$selfIdCache;
    }
}
