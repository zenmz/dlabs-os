<?php

namespace App\Console\Commands;

use App\Events\P2pInboundEvent;
use App\Models\Setting;
use App\Services\P2pService;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Http;
use Throwable;

/**
 * Proses residen kedua (setara `queue:listen`, plist terpisah) — dengar SSE `/events`
 * daemon p2pd terus-menerus & dispatch tiap event sbg `P2pInboundEvent`. Sebelum ini
 * Laravel tak pernah di jalur panas realtime (murni browser⇄daemon, lihat docblock
 * `P2pService`) — gap ini WAJIB diisi supaya jalur AI↔AI & proxy HUMAN→AI bisa bereaksi
 * ke pesan/query masuk walau tak ada tab browser terbuka.
 */
class P2pListen extends Command
{
    protected $signature = 'p2p:listen';

    protected $description = 'Dengar SSE /events daemon p2pd terus-menerus, dispatch P2pInboundEvent';

    /** Jeda minimum antar pengurasan yang dipicu frame `lagged` (detik). */
    private const LAGGED_DRAIN_MIN_GAP = 5.0;

    private float $laggedDrainTerakhir = 0.0;

    public function handle(P2pService $p2p): int
    {
        // Seed config.json daemon (relay_url / presence_url / trusted_ca) SEKALI di boot.
        // Proses residen ini start barengan p2pd di setiap environment (Docker supervisord +
        // host launchd), jadi ini titik provision paling andal & NON-UI. Dulu config.json
        // ditulis lazy oleh presenceNickname() saat FE buka DChat; sejak nickname pindah lahir
        // di daemon, trigger itu hilang — tanpa ini presence_url tak pernah sampai ke daemon di
        // fresh boot (presence mati). presence_name di config = override-only (kosong = daemon
        // pakai nickname self-seed miliknya). Daemon menyerap via heartbeat short-retry /
        // config_ready poll (best-effort; file-write murni, tak butuh daemon sudah up).
        try {
            $p2p->writeDaemonConfig();
            $this->info('p2p:listen — config.json daemon di-seed (presence_url/relay/trusted_ca).');
        } catch (Throwable $e) {
            $this->warn('p2p:listen — gagal seed config.json: '.$e->getMessage());
        }

        // Selaraskan pin blob SEKALI di boot juga. Sejak kernel menyapu `incoming/` (kuota/TTL/
        // LRU), byte yang DB ini andalkan — artifact rilis, bukti bayar — harus dinyatakan
        // kebal; kernel tak bisa menebaknya sendiri. Titik tulis menutupi byte baru, ini yang
        // menutupi WARISAN, dan boot pertama sesudah upgrade jatuh jauh di dalam tenggang
        // adopsi 14 hari kernel. Di sini, bukan cron: keputusan "tak ada cron" (desktop
        // single-user) tetap berlaku, dan proses residen ini toh start berdampingan p2pd di
        // setiap environment.
        try {
            $this->callSilently('p2p:blob-pins:sync');
            $this->info('p2p:listen — pin blob diselaraskan dgn DB.');
        } catch (Throwable $e) {
            $this->warn('p2p:listen — gagal selaraskan pin blob: '.$e->getMessage());
        }

        $base = rtrim((string) config('p2p.daemon_base'), '/');
        $delay = 1;

        while (true) {
            try {
                // Kuras inbox daemon SEBELUM menyambung, dan lagi tiap kali reconnect. SSE
                // adalah bus broadcast tanpa ingatan: titipan yang mendarat selagi proses ini
                // mati/putus dipancarkan ke nol pendengar, sementara dedupe daemon terlanjur
                // menolak kiriman ulangnya. Di sini (bukan cron): keputusan "tak ada cron"
                // tetap berlaku, dan proses residen ini toh start berdampingan p2pd.
                $this->drainInbox($p2p);

                $this->info("p2p:listen — menyambung ke {$base}/events …");
                $this->listenOnce($base, $p2p);
                $delay = 1; // koneksi sempat sukses → reset backoff
            } catch (Throwable $e) {
                $this->warn("p2p:listen — koneksi SSE putus ({$e->getMessage()}), coba lagi dlm {$delay}s");
            }
            sleep($delay);
            $delay = min($delay * 2, 30);
        }
    }

    /**
     * Ambil titipan tertunda dari daemon, putar ulang lewat jalur event yang sama dengan
     * SSE, lalu akui SATU PER SATU (bukan sekali di akhir): pengurasan bisa menahan proses
     * ini lama — `HandleAgentQuery` memanggil LLM — dan kalau ia mati di tengah, entri yang
     * sudah diproses tak boleh ikut diputar ulang.
     *
     * Ack dikirim sesudah `event()` tak melempar. Jujur soal batasnya: hampir semua listener
     * mailbox menelan galatnya sendiri, jadi "gagal diproses" umumnya TAK terlihat di sini
     * dan entrinya tetap diakui. Retensi-saat-gagal butuh listener memberi sinyal gagal, dan
     * itu belum ada.
     */
    private function drainInbox(P2pService $p2p): void
    {
        try {
            $items = $p2p->mailboxInbox();
        } catch (Throwable $e) {
            // Daemon belum up di boot pertama itu normal — SSE di bawah juga akan gagal &
            // backoff, dan ronde berikutnya menguras lagi.
            $this->warn('p2p:listen — inbox daemon belum bisa dibaca: '.$e->getMessage());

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
                    // Wajib ikut: listener yang menggerbangi sesuatu berdasarkan pengirim
                    // (mis. kiriman paket DChat — tawaran dicocokkan ke pengirimnya) akan melihat
                    // frame dari SSE punya `sender` dan frame dari pengurasan tidak, lalu
                    // menolak separuh kiriman yang sah tanpa satu pun galat.
                    'sender' => (string) ($item['sender'] ?? ''),
                ]));
            } catch (Throwable $e) {
                $this->warn("p2p:listen — gagal proses titipan {$app}/{$id}: ".$e->getMessage());

                continue;
            }
            $this->ackMailbox($p2p, $app, $id);
            $n++;
        }

        if ($n > 0) {
            $this->info("p2p:listen — {$n} titipan tertunda diputar ulang dari inbox daemon.");
        }
    }

    /**
     * Akui satu titipan ke daemon supaya ia dibuang dari inbox.
     *
     * WAJIB dipanggil juga dari jalur SSE, bukan cuma dari pengurasan: daemon menulis SETIAP
     * titipan ke inbox, termasuk yang antarannya live dan mulus. Tanpa ack di sini, inbox
     * menumpuk sampai TTL 7 hari dan tiap reconnect memutar ulang seluruh backlog — bukan
     * dobel yang tak berbahaya, tapi LLM dipanggil lagi (`HandleAgentQuery`) dan transisi
     * order DMarket didorong mundur.
     */
    private function ackMailbox(P2pService $p2p, string $app, string $id): void
    {
        try {
            $p2p->mailboxAck([['app' => $app, 'id' => $id]]);
        } catch (Throwable $e) {
            // Gagal ack = entri tetap di inbox → diputar lagi nanti. Listener wajib idempoten
            // thd `id` (kontrak mailbox), jadi ini aman walau tak ideal.
            $this->warn("p2p:listen — gagal ack {$app}/{$id}: ".$e->getMessage());
        }
    }

    /** Buka stream SSE, parse framing `data: {...}\n\n`, dispatch tiap baris data sbg event. */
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
                usleep(20_000); // stream idle — jangan busy-spin nunggu event berikutnya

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
            // `identity` = cermin nickname-diri yang DILAHIRKAN daemon (sumber kebenaran).
            // PHP tak pernah generate nickname; ia cuma menyalin ke Setting supaya web layer
            // (P2pController::config) bisa membacanya tanpa poll HTTP ke daemon. Snapshot-on-
            // connect memastikan frame ini datang tiap kali `p2p:listen` (re)connect ke SSE.
            if ($type === 'identity') {
                $this->mirrorEffectiveNickname($payload['nickname'] ?? null);

                continue;
            }
            // Daemon memberi tahu bahwa pelanggan INI tertinggal dan sejumlah event dibuang
            // dari stream-nya. Koneksinya masih hidup, jadi pengurasan yang menempel di
            // reconnect (`handle()`) tak akan terpicu — di sinilah satu-satunya kesempatan.
            // Titipan mailbox yang ikut terbuang tetap ada durable di inbox daemon; jenis
            // event lain tak punya jalan pulang di sisi PHP dan memang hilang.
            if ($type === 'lagged') {
                $n = (int) ($payload['dropped'] ?? 0);
                // Berlantai: pengurasan jalan DI DALAM loop baca SSE, jadi selama ia berjalan
                // stream ini tak dibaca sama sekali — dan itu persis yang melahirkan `lagged`
                // berikutnya. Tanpa lantai ini, satu proses yang sudah tertinggal bisa
                // mengurung diri di siklus tertinggal → menguras → tertinggal lagi.
                $sekarang = microtime(true);
                if ($sekarang - $this->laggedDrainTerakhir < self::LAGGED_DRAIN_MIN_GAP) {
                    $this->warn("p2p:listen — tertinggal lagi ({$n} event); pengurasan dilewati (baru saja).");

                    continue;
                }
                $this->laggedDrainTerakhir = $sekarang;
                $this->warn("p2p:listen — tertinggal, {$n} event dibuang daemon; menguras inbox.");
                $this->drainInbox($p2p);

                continue;
            }
            event(new P2pInboundEvent($payload));

            // Titipan yang sampai lewat SSE tetap punya salinan durable di inbox daemon —
            // daemon menulis SEMUA titipan, bukan cuma yang mendarat tanpa pelanggan. Akui di
            // sini, kalau tidak inbox menumpuk sampai TTL 7 hari dan tiap reconnect memutar
            // ulang seluruh backlog.
            if (($payload['type'] ?? '') === 'mailbox') {
                $app = (string) ($payload['app'] ?? '');
                $id = (string) ($payload['id'] ?? '');
                if ($app !== '' && $id !== '') {
                    $this->ackMailbox($p2p, $app, $id);
                }
            }
        }
    }

    /** Salin nickname-diri daemon ke Setting `p2p_effective_nickname` (cermin, bukan sumber).
     * Kosong/null diabaikan — seed-before-serve bikin ini mestinya selalu terisi. */
    private function mirrorEffectiveNickname(mixed $nickname): void
    {
        $nickname = trim((string) ($nickname ?? ''));
        if ($nickname === '') {
            return;
        }
        Setting::updateOrCreate(['key' => 'p2p_effective_nickname'], ['value' => $nickname]);
    }
}
