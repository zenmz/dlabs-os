<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use App\Widgets\AiChat\Exceptions\ContactAnswerRefused;
use App\Widgets\AiChat\Services\AiChatService;
use App\Widgets\AiChat\Services\DelegateService;
use App\Widgets\AiChat\Support\KnownContacts;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Log;
use Illuminate\Validation\ValidationException;
use Throwable;

/**
 * Jalur HUMAN→AI (opsional, toggle manual): pesan DChat masuk dari kontak lain, dan
 * pemilik node ini sedang away + toggle "biarkan asistenku menjawab" aktif → asisten AI
 * lokal membalas ATAS NAMA pemilik, tetap di dokumen DChat yang sama (sisi A tak perlu
 * tahu bedanya) — tag `origin: ai_proxy` supaya UI bisa tampilkan beda dari balasan
 * manusia asli.
 *
 * DChat kini = dokumen CRDT (bukan lagi event `message` daemon lama). Pesan
 * masuk = event SSE `change` dengan key `msg:{author}:{ts}` pada topik doc percakapan;
 * balasan ditulis lewat `P2pService::docPut()`. Dijawab `AiChatService::answerContact`
 * (sesi terisolasi, ADR-059) dengan session id per-topic `p2p-delegate:{topic}`, terpisah dari
 * sesi pribadi AI Chat pemilik. Author di luar direktori kontak tak dijawab.
 */
class HandleDelegateProxyReply
{
    public function __construct(
        private AiChatService $aiChat,
        private P2pService $p2p,
        private DelegateService $delegate,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $event = $event->payload;
        if (($event['type'] ?? null) !== 'change') {
            return;
        }

        $topic = (string) ($event['topic'] ?? '');
        $key = (string) ($event['key'] ?? '');
        // Hanya pesan DChat: key `msg:{author}:{ts}`. Entri doc lain (receipt, meta,
        // reaction) diabaikan. TODO(dchat-delegate): konfirmasi konvensi key/value
        // final saat FE DChat sudah migrasi ke model dokumen (belum saat migrasi ini).
        if ($topic === '' || ! str_starts_with($key, 'msg:')) {
            return;
        }

        // value doc = string (json). Bentuk: { text, origin? , ... }.
        $value = $event['value'] ?? null;
        if (is_string($value)) {
            $value = json_decode($value, true);
        }
        if (! is_array($value)) {
            return;
        }

        // Cegah loop: jangan balas pesan yang asalnya sendiri sudah proxy AI.
        if (($value['origin'] ?? 'human') === 'ai_proxy') {
            return;
        }

        // Author dari key `msg:{author}:{ts}` — jangan balas pesan sendiri.
        $author = explode(':', $key)[1] ?? '';
        $text = (string) ($value['text'] ?? '');
        if ($text === '' || $author === '' || $author === $this->selfId()) {
            return;
        }

        if (! $this->delegate->enabled() || ! $this->p2p->isAway()) {
            return;
        }
        if (! KnownContacts::has($this->p2p, $author)) {
            return;
        }

        try {
            $reply = $this->aiChat->answerContact('p2p-delegate:'.$topic, $text)['reply'];
        } catch (ContactAnswerRefused) {
            return;
        } catch (ValidationException $e) {
            Log::warning('ai-chat: proksi DChat tak terjawab: '.collect($e->errors())->flatten()->first());

            return;
        } catch (Throwable $e) {
            report($e);

            return; // best-effort — diam kalau asisten gagal, jangan ganggu percakapan
        }
        if (trim($reply) === '') {
            return;
        }

        try {
            $this->p2p->docPut($topic, 'msg:'.$this->selfId().':'.(int) (microtime(true) * 1000), [
                'text' => $reply,
                'origin' => 'ai_proxy',
            ]);
        } catch (Throwable) {
            // peer offline/daemon gagal — best-effort, tak ada retry di jalur proxy ini
        }
    }

    // Static: proses `p2p:listen` long-running, identitas daemon tak pernah berubah
    // selama proses hidup — hindari 1 HTTP call ekstra per pesan masuk.
    private static ?string $selfIdCache = null;

    private function selfId(): string
    {
        if (self::$selfIdCache === null) {
            self::$selfIdCache = (string) (Http::acceptJson()->get($this->p2p->daemonBase().'/identity')
                ->json('endpoint_id') ?? '');
        }

        return self::$selfIdCache;
    }
}
