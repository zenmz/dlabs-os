<?php

namespace App\Widgets\AiChat\Mcp\Tools;

use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Support\RecallQuery;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Collection;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * Cari kembali obrolan lama lintas sesi dari tabel `ai_chat_messages`.
 *
 * Dulu ini `where('content','like','%'.$query.'%')` + `latest()->limit(5)`, dan tiga hal di
 * situ salah sekaligus: query dua kata cuma cocok kalau kedua kata berdampingan persis (mode
 * gagal paling sering untuk "yang dulu kita bahas soal X Y"), hasilnya diurut TERBARU alih-alih
 * paling relevan, dan potongannya diambil dari awal pesan sehingga kata yang dicari sering tak
 * ikut terlihat. Yang diperbaiki karena itu bukan mesin pencariannya (FTS5 ditolak sadar —
 * lihat `RecallQuery`) melainkan cara mencocokkan, memeringkat, dan memotong.
 *
 * Kandidat disaring di SQL (LIKE per token, murah & pakai index yang ada), peringkat dihitung
 * di PHP karena skornya butuh logika yang tak jelas/murah diungkapkan di SQLite dan jumlah
 * kandidatnya kecil.
 */
class RecallTool extends Tool
{
    protected string $name = 'recall';

    protected string $description = 'Cari kembali obrolan LAMA dengan user (lintas semua sesi chat, bukan cuma sesi ini) berdasarkan kata kunci. Semua kata yang kamu kirim harus muncul di pesan yang sama, jadi kirimlah 2-3 kata kunci topik (bukan kalimat panjang); pakai "tanda kutip" untuk frasa persis. Pakai saat user merujuk sesuatu "yang kemarin/dulu kita bahas" yang tidak ada di percakapan berjalan.';

    /** Batas hasil yang boleh diminta model. */
    private const LIMIT_DEFAULT = 5;

    private const LIMIT_MAX = 20;

    /**
     * Maksimal hasil dari SATU sesi. Tanpa ini, satu obrolan panjang yang menyebut kata itu
     * berkali-kali memakan seluruh jatah hasil, dan recall lintas-sesi kehilangan gunanya.
     */
    private const PER_SESSION_CAP = 2;

    /** Baris kandidat yang ditarik ke PHP sebelum diperingkat. */
    private const CANDIDATE_LIMIT = 200;

    public function schema(JsonSchema $schema): array
    {
        return [
            'query' => $schema->string()
                ->description('Kata kunci yang dicari di isi pesan lama. Semua kata harus muncul di pesan yang sama; pakai "tanda kutip" untuk frasa persis.')
                ->required(),
            'limit' => $schema->integer()
                ->description('Jumlah hasil maksimum (default 5, maksimal 20).'),
        ];
    }

    public function handle(Request $request): Response
    {
        $tokens = RecallQuery::tokens((string) $request->get('query'));

        if ($tokens === []) {
            return Response::text('Query kosong — kirim minimal satu kata kunci (2 huruf atau lebih).');
        }

        $limit = max(1, min(self::LIMIT_MAX, (int) ($request->get('limit') ?: self::LIMIT_DEFAULT)));

        // Semua token harus ada (AND). Ini yang membuat "gerbang core" menemukan pesan yang
        // menyebut keduanya berjauhan — hal yang mustahil dengan satu LIKE atas query utuh.
        $kandidat = $this->candidates($tokens, ketat: true);
        $longgar = false;

        if ($kandidat->isEmpty() && count($tokens) > 1) {
            // Jangan pulang dengan tangan kosong kalau salah satu kata sekadar meleset. Tapi
            // hasil longgar HARUS diberi tahu: asisten yang mengira ini kecocokan penuh akan
            // menjawab user dengan keyakinan yang tak dimiliki datanya.
            $kandidat = $this->candidates($tokens, ketat: false);
            $longgar = true;
        }

        if ($kandidat->isEmpty()) {
            return Response::text("Tidak ada obrolan lama yang cocok dengan '".implode(' ', $tokens)."'.");
        }

        $sekarang = time();
        $berperingkat = $kandidat
            ->map(function (AiChatMessage $m) use ($tokens, $sekarang) {
                $umur = (int) floor(($sekarang - strtotime((string) $m->created_at)) / 86400);
                $m->setAttribute('recall_score', RecallQuery::score((string) $m->content, (string) $m->role, $tokens, $umur));

                return $m;
            })
            ->filter(fn (AiChatMessage $m) => $m->getAttribute('recall_score') > 0)
            ->sortByDesc(fn (AiChatMessage $m) => $m->getAttribute('recall_score'));

        // Pemilihan dilakukan satu per satu (bukan pipeline collection) karena dua batasnya
        // saling bergantung: jatah per-sesi, DAN penolakan pesan yang sudah ikut tampil sebagai
        // tetangga hasil lain. Tanpa yang kedua, satu tanya-jawab yang cocok di kedua sisinya
        // memakan dua slot untuk isi yang sama — terbukti di data nyata: "resource komputer"
        // mengembalikan pertanyaan user dan jawaban asisten dari percakapan yang sama, masing-
        // masing dengan yang satunya sebagai tetangga.
        $terpilih = collect();
        $perSesi = [];
        $tercakup = [];
        foreach ($berperingkat as $m) {
            if ($terpilih->count() >= $limit) {
                break;
            }
            if (in_array($m->id, $tercakup, true)) {
                continue;
            }
            $sesi = (string) $m->session_id;
            if (($perSesi[$sesi] ?? 0) >= self::PER_SESSION_CAP) {
                continue;
            }

            $tetangga = $this->neighbour($m);
            $m->setRelation('recallNeighbour', $tetangga);
            $terpilih->push($m);
            $perSesi[$sesi] = ($perSesi[$sesi] ?? 0) + 1;
            $tercakup[] = $m->id;
            if ($tetangga !== null) {
                $tercakup[] = $tetangga->id;
            }
        }

        if ($terpilih->isEmpty()) {
            return Response::text("Tidak ada obrolan lama yang cocok dengan '".implode(' ', $tokens)."'.");
        }

        $blok = $terpilih->map(fn (AiChatMessage $m) => $this->render($m, $tokens))->implode("\n\n");

        $kepala = $longgar
            ? "Tidak ada pesan yang memuat SEMUA kata itu. Berikut yang memuat sebagian saja — perlakukan sebagai petunjuk lemah, bukan jawaban:\n\n"
            : '';

        return Response::text($kepala.$blok);
    }

    /**
     * @param  string[]  $tokens
     * @return Collection<int, AiChatMessage>
     */
    private function candidates(array $tokens, bool $ketat): Collection
    {
        return AiChatMessage::query()
            // Transkrip jalur kontak P2P bukan obrolan dengan user, dan isinya dikendalikan kontak.
            ->where('session_id', 'not like', 'p2p-%')
            ->where(function (Builder $q) use ($tokens, $ketat) {
                foreach ($tokens as $token) {
                    $ketat
                        ? $q->where('content', 'like', '%'.$token.'%')
                        : $q->orWhere('content', 'like', '%'.$token.'%');
                }
            })
            ->latest('id')
            ->limit(self::CANDIDATE_LIMIT)
            ->get();
    }

    /**
     * Satu blok hasil + SATU pesan tetangga dalam sesi yang sama. Tetangga itu penting:
     * jawaban asisten yang cocok tanpa pertanyaan yang memicunya sering tak bisa ditafsirkan,
     * dan sebaliknya pertanyaan user tanpa jawabannya tak memberi tahu apa yang diputuskan.
     *
     * @param  string[]  $tokens
     */
    private function render(AiChatMessage $m, array $tokens): string
    {
        $speaker = $m->role === 'user' ? 'User' : 'Asisten';
        $waktu = (string) $m->created_at;
        $relatif = $m->created_at?->diffForHumans() ?? '';

        $teks = "[{$waktu} · {$relatif} · sesi {$m->session_id} · {$speaker}]\n"
            .RecallQuery::snippet((string) $m->content, $tokens);

        // Tetangganya sudah diambil saat seleksi (dipakai juga untuk menolak duplikasi
        // percakapan), jadi jangan query ulang di sini.
        $tetangga = $m->relationLoaded('recallNeighbour') ? $m->getRelation('recallNeighbour') : $this->neighbour($m);
        if ($tetangga !== null) {
            $labelTetangga = $tetangga->role === 'user' ? 'User' : 'Asisten';
            $arah = $tetangga->id < $m->id ? 'sebelumnya' : 'lanjutannya';
            $teks .= "\n  ↳ {$arah} ({$labelTetangga}): ".RecallQuery::snippet((string) $tetangga->content, $tokens, 80);
        }

        return $teks;
    }

    private function neighbour(AiChatMessage $m): ?AiChatMessage
    {
        $query = AiChatMessage::query()->where('session_id', $m->session_id);

        return $m->role === 'assistant'
            ? $query->where('id', '<', $m->id)->latest('id')->first()
            : $query->where('id', '>', $m->id)->oldest('id')->first();
    }
}
