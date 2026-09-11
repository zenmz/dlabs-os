<?php

namespace App\Widgets\AiChat\Support;

/**
 * Logika pencarian `recall` yang tak menyentuh database — supaya bisa diuji langsung, dan
 * supaya `RecallTool` tinggal merangkai kandidat + format keluaran.
 *
 * **Kenapa bukan FTS5.** Pada ukuran data saat ini (ratusan pesan, ratusan KB), LIKE atas segitu selesai
 * seketika, jadi FTS5 tak membeli kecepatan apa pun yang terasa — sementara ia menambah tabel
 * virtual, trigger sinkron, dan satu jalur lagi yang harus diingat saat `widget:uninstall
 * --purge`. Yang benar-benar rusak adalah KUALITAS pencariannya, dan itu tak butuh mesin baru:
 * pencocokan per-token, peringkat, dan potongan yang memuat kata yang dicari. Ambang kapan
 * FTS5 layak ditinjau ulang ada di `docs/00-reference/50-workspace/50-mcp-tools.md`.
 */
final class RecallQuery
{
    /** Token lebih pendek dari ini dibuang — "di"/"ke"/"ya" cocok di mana-mana, jadi ia bukan sinyal. */
    private const MIN_TOKEN_LENGTH = 2;

    /**
     * Pecah query jadi token pencarian. `"frasa dikutip"` dipertahankan utuh supaya user
     * (lewat asisten) tetap punya cara meminta kecocokan persis — itu satu-satunya hal yang
     * hilang saat kita berhenti memperlakukan seluruh query sebagai satu substring.
     *
     * @return string[] token lowercase, unik, urutan pertama-muncul dipertahankan
     */
    public static function tokens(string $query): array
    {
        $query = mb_strtolower(trim($query));
        if ($query === '') {
            return [];
        }

        $tokens = [];
        // Frasa dalam kutip dulu, lalu sisanya dipecah per kata.
        if (preg_match_all('/"([^"]+)"/u', $query, $matches)) {
            foreach ($matches[1] as $phrase) {
                $phrase = trim($phrase);
                if ($phrase !== '') {
                    $tokens[] = $phrase;
                }
            }
            $query = preg_replace('/"[^"]+"/u', ' ', $query) ?? $query;
        }

        foreach (preg_split('/[^\p{L}\p{N}_-]+/u', $query, -1, PREG_SPLIT_NO_EMPTY) ?: [] as $word) {
            if (mb_strlen($word) >= self::MIN_TOKEN_LENGTH) {
                $tokens[] = $word;
            }
        }

        return array_values(array_unique($tokens));
    }

    /**
     * Skor relevansi satu pesan. Tiga aturan yang menentukan urutannya, disusun sengaja:
     *
     * 1. CAKUPAN TOKEN mendominasi — pesan yang memuat DUA kata yang dicari selalu di atas
     *    pesan yang cuma memuat satu, berapa pun kali kata itu diulang. Ini justru inti
     *    perbaikannya: `recall` lama mustahil menemukan dua kata yang berjauhan.
     * 2. Pengulangan menambah sedikit saja (akar, bukan linier) — pesan panjang yang kebetulan
     *    menyebut satu kata sepuluh kali tak boleh mengalahkan pesan yang menyebut keduanya.
     * 3. Kebaruan cuma PEMECAH SERI, dan bentuknya BONUS TAMBAHAN (maksimal +2), bukan
     *    pengali. Ini bukan detail gaya: versi pertama memakai pengali dengan lantai 0.5, dan
     *    tesnya langsung menunjukkan pesan lama bercakupan-dua-token (20,5 × 0,5 = 10,25) KALAH
     *    dari pesan hari ini bercakupan-satu-token (10,5) — peluruhan itu menelan seluruh jarak
     *    antar-cakupan, jadi aturan (1) di atas cuma janji kosong. Sebagai bonus aditif kecil,
     *    beda cakupan (10 poin) selalu lebih besar dari beda usia (maksimum 2 poin).
     *
     * Bonus kecil untuk pesan `user`: pertanyaan aslinya biasanya lebih menandai topik
     * daripada jawaban panjang asisten, dan dari situ tetangganya bisa ditarik.
     *
     * @param  string[]  $tokens
     */
    public static function score(string $content, string $role, array $tokens, int $ageDays): float
    {
        if ($tokens === []) {
            return 0.0;
        }

        $haystack = mb_strtolower($content);
        $cakupan = 0;
        $ulangan = 0;
        foreach ($tokens as $token) {
            $hits = mb_substr_count($haystack, $token);
            if ($hits > 0) {
                $cakupan++;
                $ulangan += $hits;
            }
        }

        if ($cakupan === 0) {
            return 0.0;
        }

        $skor = $cakupan * 10.0 + sqrt(max(0, $ulangan - $cakupan));

        if ($role === 'user') {
            $skor += 0.5;
        }

        // Bonus kebaruan: +2 hari ini, meluruh lurus ke 0 pada hari ke-360. Selalu lebih kecil
        // dari satu langkah cakupan token (10), jadi ia hanya memisahkan hasil yang setara.
        return $skor + 2.0 * max(0.0, 1.0 - (max(0, $ageDays) / 360));
    }

    /**
     * Potongan di SEKITAR kecocokan pertama, bukan dari awal pesan.
     *
     * `Str::limit($content, 500)` yang lama gampang mengembalikan 500 karakter yang tak memuat
     * satu pun kata yang dicari — asisten lalu menerima konteks yang tak menjawab apa-apa dan
     * tak punya cara tahu bahwa bagian yang relevan terpotong.
     *
     * @param  string[]  $tokens
     */
    public static function snippet(string $content, array $tokens, int $radius = 120): string
    {
        $content = trim(preg_replace('/\s+/u', ' ', $content) ?? $content);
        $panjang = mb_strlen($content);
        $maks = $radius * 2;

        if ($panjang <= $maks) {
            return $content;
        }

        $posisi = null;
        $haystack = mb_strtolower($content);
        foreach ($tokens as $token) {
            $found = mb_strpos($haystack, $token);
            if ($found !== false && ($posisi === null || $found < $posisi)) {
                $posisi = $found;
            }
        }

        if ($posisi === null) {
            return mb_substr($content, 0, $maks).'…';
        }

        $mulai = max(0, $posisi - $radius);
        $petikan = mb_substr($content, $mulai, $maks);

        return ($mulai > 0 ? '…' : '').$petikan.($mulai + $maks < $panjang ? '…' : '');
    }
}
