<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Widgets\AiChat\Mcp\Tools\RecallTool;
use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Support\RecallQuery;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Laravel\Mcp\Request as McpRequest;
use Tests\TestCase;

/**
 * Tool `recall` dipanggil MODEL sendiri mid-chat, jadi yang diuji di sini adalah hal-hal yang
 * TAK BISA dikoreksi model kalau salah: apakah pesan yang benar ikut terjaring, apakah yang
 * paling relevan naik ke atas, dan apakah potongan yang dikirim benar-benar memuat bagian yang
 * dicari. Pola pemanggilan mengikuti `tests/Feature/DCode/SetTaskDescriptionToolTest.php`
 * (instansiasi tool + `handle()` langsung, tanpa jaringan/MCP transport).
 */
class RecallToolTest extends TestCase
{
    use RefreshDatabase;

    private function pesan(string $session, string $role, string $content, string $waktu = '-1 day'): AiChatMessage
    {
        $m = AiChatMessage::create(['session_id' => $session, 'role' => $role, 'content' => $content]);
        $m->created_at = now()->parse($waktu);
        $m->save();

        return $m;
    }

    private function jalankan(array $args): string
    {
        return (string) (new RecallTool)->handle(new McpRequest($args))->content();
    }

    /** Mode gagal utama tool lama: dua kata yang berjauhan di satu pesan tak pernah ketemu. */
    public function test_menemukan_dua_kata_yang_berjauhan_dalam_satu_pesan(): void
    {
        $this->pesan('s1', 'user', 'Aku mau tanya soal gerbang lisensi yang mengunci core desktop itu.');

        $teks = $this->jalankan(['query' => 'gerbang core']);

        $this->assertStringContainsString('gerbang lisensi', $teks);
        $this->assertStringNotContainsString('Tidak ada obrolan lama', $teks);
    }

    /** Cakupan token harus mengalahkan kebaruan — kalau tidak, ini balik jadi `latest()`. */
    public function test_pesan_yang_memuat_semua_kata_menang_atas_yang_lebih_baru(): void
    {
        $this->pesan('s1', 'user', 'Catatan lama: gerbang core dibahas panjang lebar di sini.', '-20 days');
        $this->pesan('s2', 'user', 'Baru kemarin aku sebut gerbang saja tanpa kata satunya.', '-1 hour');

        $teks = $this->jalankan(['query' => 'gerbang core']);

        $this->assertStringContainsString('Catatan lama', $teks);
        $posisiLama = strpos($teks, 'Catatan lama');
        $posisiBaru = strpos($teks, 'Baru kemarin');
        if ($posisiBaru !== false) {
            $this->assertLessThan($posisiBaru, $posisiLama, 'pesan dengan cakupan token penuh harus di atas');
        }
    }

    /** Potongan lama diambil dari awal pesan, jadi kata yang dicari sering tak ikut terlihat. */
    public function test_potongan_memuat_kata_yang_dicari_bukan_awal_pesan(): void
    {
        $pembuka = str_repeat('basa basi pembuka yang panjang sekali. ', 30);
        $this->pesan('s1', 'assistant', $pembuka.'Jawabannya: pakai presence_seen untuk stempel liveness.');

        $teks = $this->jalankan(['query' => 'presence_seen']);

        $this->assertStringContainsString('presence_seen', $teks);
    }

    /** Satu sesi cerewet tak boleh memakan seluruh jatah hasil. */
    public function test_satu_sesi_maksimal_dua_hasil(): void
    {
        for ($i = 0; $i < 5; $i++) {
            $this->pesan('s-ramai', 'user', "Pesan ke-{$i} soal metrics daemon.", '-'.($i + 1).' days');
        }
        $this->pesan('s-lain', 'user', 'Sekali saja menyebut metrics daemon di sesi lain.', '-10 days');

        $teks = $this->jalankan(['query' => 'metrics daemon']);

        $this->assertSame(2, substr_count($teks, 'sesi s-ramai'), 'maksimal 2 hasil per sesi');
        $this->assertStringContainsString('sesi s-lain', $teks);
    }

    /** Hasil longgar boleh dikembalikan, tapi TIDAK boleh menyamar sebagai kecocokan penuh. */
    public function test_jatuh_ke_pencocokan_longgar_dan_mengakuinya(): void
    {
        $this->pesan('s1', 'user', 'Cuma menyebut gerbang, tak pernah menyebut kata satunya.');

        $teks = $this->jalankan(['query' => 'gerbang kuantum']);

        $this->assertStringContainsString('sebagian saja', $teks);
        $this->assertStringContainsString('Cuma menyebut gerbang', $teks);
    }

    public function test_query_kosong_dijawab_ramah_tanpa_menyentuh_database(): void
    {
        $this->pesan('s1', 'user', 'apa pun');

        $this->assertStringContainsString('Query kosong', $this->jalankan(['query' => '   ...  ']));
    }

    public function test_menyertakan_pesan_tetangga_dalam_sesi_yang_sama(): void
    {
        $this->pesan('s1', 'user', 'Kenapa daemon p2p tak mau connect?', '-3 days');
        $this->pesan('s1', 'assistant', 'Karena presence bohong soal tetangga swarm.', '-3 days');

        $teks = $this->jalankan(['query' => 'presence bohong']);

        $this->assertStringContainsString('↳', $teks);
        $this->assertStringContainsString('Kenapa daemon p2p', $teks, 'pertanyaan pemicunya harus ikut');
    }

    /**
     * Terlihat di data nyata sebelum diperbaiki: query yang cocok di pertanyaan DAN jawabannya
     * memakan dua slot untuk satu percakapan yang sama, masing-masing membawa yang satunya
     * sebagai tetangga.
     */
    public function test_satu_percakapan_tak_memakan_dua_slot(): void
    {
        $this->pesan('s1', 'user', 'aku pingin lihat resource komputer', '-2 days');
        $this->pesan('s1', 'assistant', 'Ini resource komputer Anda saat ini: CPU 25%.', '-2 days');
        $this->pesan('s2', 'user', 'bahas resource komputer lagi dong', '-5 days');

        $teks = $this->jalankan(['query' => 'resource komputer']);

        $this->assertSame(1, substr_count($teks, 'sesi s1'), 'percakapan yang sama cuma boleh sekali');
        $this->assertStringContainsString('sesi s2', $teks);
    }

    public function test_limit_dibatasi_maksimum(): void
    {
        for ($i = 0; $i < 30; $i++) {
            $this->pesan("s{$i}", 'user', "Bahas widget metrics nomor {$i}.", '-'.($i + 1).' days');
        }

        $teks = $this->jalankan(['query' => 'widget metrics', 'limit' => 999]);

        $this->assertSame(20, substr_count($teks, '· sesi '), 'limit harus di-clamp ke 20');
    }

    // --- helper murni ---------------------------------------------------------------

    public function test_tokens_menghormati_frasa_dalam_kutip_dan_membuang_kata_satu_huruf(): void
    {
        $this->assertSame(['gerbang core', 'lisensi'], RecallQuery::tokens('"gerbang core" a lisensi'));
    }

    public function test_skor_nol_kalau_tak_satu_pun_token_cocok(): void
    {
        $this->assertSame(0.0, RecallQuery::score('halo dunia', 'user', ['kuantum'], 0));
    }

    public function test_kebaruan_hanya_pemecah_seri_bukan_penentu(): void
    {
        $baruSatuToken = RecallQuery::score('cuma gerbang', 'user', ['gerbang', 'core'], 0);
        $lamaDuaToken = RecallQuery::score('gerbang dan core', 'user', ['gerbang', 'core'], 300);

        $this->assertGreaterThan($baruSatuToken, $lamaDuaToken);
    }
}
