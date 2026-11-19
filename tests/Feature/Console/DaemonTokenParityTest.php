<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Tests\TestCase;

/**
 * Token manifest dibaca DUA kali: PHP (`DaemonManager::tokens()`) saat
 * `daemon:sync`/`daemon:build`/render descriptor, dan Go (`unit.Token()`) saat drunnerd
 * membangun & menjalankan unit sendiri.
 *
 * Token yang cuma dikenal satu sisi tak menghasilkan galat: yang tak dikenal dibiarkan
 * UTUH dan berangkat apa adanya ke argv atau ke perintah build. Gejalanya berupa
 * `cp {CARGO_OUT}/p2pd …` yang gagal menyebut sebabnya, atau — lebih buruk — path berisi
 * kurung kurawal yang terbentuk diam-diam.
 */
class DaemonTokenParityTest extends TestCase
{
    public function test_himpunan_token_php_dan_go_sama(): void
    {
        $go = base_path('daemons/drunner/unit/token.go');
        $this->assertFileExists($go);

        preg_match('/func Token\([^)]*\)[^{]*\{(.*?)\n\}/s', (string) file_get_contents($go), $m);
        $this->assertNotEmpty($m[1] ?? '', 'Blok func Token() tak terbaca — kalau bentuknya berubah, perbarui penjaga ini.');

        preg_match_all('/"(\{[A-Z_]+\})"/', $m[1], $cocok);
        $tokenGo = array_unique($cocok[1]);
        sort($tokenGo);

        // {PORT}/{SOCKET} sengaja tak dibandingkan: keduanya diturunkan dari blok daemon-nya
        // sendiri, jadi PHP hanya menambahkannya saat config-nya diberikan.
        $tokenPhp = array_keys(app(DaemonManager::class)->tokens('p2p', null));
        sort($tokenPhp);

        $this->assertSame(
            $tokenGo,
            $tokenPhp,
            "Himpunan token PHP dan Go berbeda. Token yang cuma dikenal satu sisi dibiarkan utuh oleh sisi lain, dan berangkat apa adanya ke argv.\nGo : ".implode(' ', $tokenGo)."\nPHP: ".implode(' ', $tokenPhp)
        );
    }

    /**
     * Nilai {EXE} harus sama di kedua sisi untuk mesin YANG SAMA. Cross-compile hanya ada di
     * sisi PHP — runner tak pernah membangun untuk mesin lain — tapi nilai native-nya wajib
     * sepakat, kalau tidak `ready` menunjuk berkas yang tak pernah dibuat sisi satunya.
     */
    public function test_nilai_exe_native_sepakat(): void
    {
        $token = app(DaemonManager::class)->tokens('p2p', null);

        $this->assertSame(PHP_OS_FAMILY === 'Windows' ? '.exe' : '', $token['{EXE}']);
        $this->assertSame('target/release', $token['{CARGO_OUT}'], 'Sasaran native harus memakai target/release — sama dengan yang dipakai drunnerd.');
    }

    public function test_token_yang_dibuat_relatif_untuk_build_sama_di_php_dan_go(): void
    {
        preg_match('/func BuildToken\([^)]*\)[^{]*\{(.*?)\n\}/s', (string) file_get_contents(base_path('daemons/drunner/unit/token.go')), $m);
        $this->assertNotEmpty($m[1] ?? '', 'Blok func BuildToken() tak terbaca — kalau bentuknya berubah, perbarui penjaga ini.');
        preg_match_all('/"(\{[A-Z_]+\})"/', $m[1], $go);

        $manajer = app(DaemonManager::class);
        $php = array_keys(array_diff_assoc($manajer->buildTokens('p2p'), $manajer->tokens('p2p')));

        $this->assertEqualsCanonicalizing($go[1], $php);
    }
}
