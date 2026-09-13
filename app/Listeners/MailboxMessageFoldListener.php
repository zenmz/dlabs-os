<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Sisi TERIMA pesan percakapan via mailbox (spine keandalan dual-carry, WS-A) — fold payload
 * mailbox ke doc CRDT dgn key deterministik `msg:{author}:{ts}` yang SAMA dgn jalur gossip.
 *
 * Cakupannya hari ini satu app: `dchat`. Filter itu sengaja ada — payload `{topic,author,ts}`
 * bukan bentuk milik app ini sendiri, jadi tanpa filter frame paket lain ikut terlipat
 * jadi pesan ber-`origin: human`.
 *
 * Kenapa di sini (bukan cuma browser): `p2p:listen` residen selalu hidup (plist), jadi
 * pesan yang tiba lewat mailbox tetap TERSIMPAN ke riwayat walau TAK ada tab browser
 * terbuka — persis yang menutup keluhan "kirim pesan gak sampai kalau app penerima
 * tertutup". Idempoten: put key sama = LWW no-op kalau snapshot gossip/echo browser juga
 * membawanya. Pola filter `type=mailbox && app=dchat` sama listener mailbox order.
 * Frame rusak di-log & lanjut (jangan jatuhkan koneksi SSE p2p:listen).
 */
class MailboxMessageFoldListener
{
    public function __construct(private readonly P2pService $p2p) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== 'dchat') {
            return;
        }
        if (($frame['msg_type'] ?? null) !== 'msg') {
            return;
        }

        $p = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($p) || empty($p['topic']) || empty($p['author']) || ! isset($p['ts'])) {
            return;
        }

        try {
            // Daftarkan kunci enkripsi 1:1 (WS-E-P1) sebelum fold — supaya value yang ditulis
            // server-side ikut terenkripsi (bukan plaintext) saat di-broadcast ke gossip.
            // author = pengirim (peer dari sisi kita); daemon derive ECDH dari enc_pubkey-nya.
            $this->p2p->setDocKey($p['topic'], (string) $p['author']);
            $value = isset($p['file'])
                ? ['file' => $p['file'], 'origin' => 'human']            // pesan file/voice (WS-G)
                : ['text' => $p['text'] ?? '', 'replyTo' => $p['replyTo'] ?? null, 'origin' => 'human'];
            $this->p2p->docPut($p['topic'], "msg:{$p['author']}:{$p['ts']}", $value);
        } catch (Throwable $e) {
            Log::warning('MailboxMessageFoldListener: gagal fold pesan mailbox ke doc', [
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }

        $this->pullFileBytes($p);
    }

    /**
     * Metadata file sampai lewat mailbox walau penerima offline, tapi BYTE-nya tidak — itu
     * ditarik terpisah dari pengirim (`/blobs/pull`). Tarik di sini supaya byte ikut mendarat
     * tanpa perlu ada tab browser terbuka, alasan yang sama listener ini ada.
     *
     * Sengaja di luar try/catch fold: menarik byte itu usaha terbaik, kegagalannya tak boleh
     * membatalkan pesan yang sudah masuk riwayat. Pengirim offline = wajar (penerima nanti
     * menarik ulang saat pengirim online, lihat stores/conversations.svelte.js).
     */
    private function pullFileBytes(array $p): void
    {
        $id = $p['file']['id'] ?? null;

        if (! is_string($id) || $id === '' || $this->p2p->blobHas($id)) {
            return;
        }

        try {
            $this->p2p->blobPull((string) $p['author'], $id);
        } catch (Throwable $e) {
            Log::info('MailboxMessageFoldListener: byte file belum bisa ditarik, menyusul saat pengirim online', [
                'blob' => $id,
                'peer' => $p['author'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }
}
