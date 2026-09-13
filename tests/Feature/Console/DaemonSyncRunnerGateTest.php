<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Illuminate\Support\Facades\Http;
use PHPUnit\Framework\MockObject\MockObject;
use RuntimeException;
use Tests\TestCase;

/**
 * Gerbang yang menghalangi daemon:sync menulis plist untuk daemon yang sudah
 * pindah tuan ke drunner.
 *
 * KELAS CACAT YANG DIJAGA DI SINI TIDAK BERTERIAK. `drunnerd ambil-alih <slug>`
 * membongkar plist slug itu lalu menjalankan daemonnya sendiri; sync yang tetap
 * merender plist untuk slug yang sama menyalakan SALINAN KEDUA — dua metricsd
 * berebut port 3030, dua aichatd berebut satu socket. Tak ada galat yang muncul,
 * dan gejalanya (daemon yang berperilaku aneh) tak pernah menyebut sync sebagai
 * penyebabnya.
 *
 * sync() sungguhan menjalankan build, launchctl, dan menulis ke
 * ~/Library/LaunchAgents — semuanya nyata di mesin ini. Karena itu yang diuji
 * adalah SAMBUNGANNYA: renderPlist/bootstrap dituntut tak pernah dipanggil untuk
 * slug yang dipegang runner.
 */
class DaemonSyncRunnerGateTest extends TestCase
{
    protected function setUp(): void
    {
        parent::setUp();

        // This whole class tests the plist gate, and Windows has no launchd: sync() stops there
        // after the build. Skipped, NOT loosened — the gate stays fully guarded on macOS, the only
        // platform where it can go wrong.
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('Gerbang plist khusus launchd; Windows tak punya padanannya.');
        }
    }

    private function tokenPalsu(string $isi = 'token-uji'): string
    {
        $path = sys_get_temp_dir().'/drunner-uji-token-'.getmypid();
        file_put_contents($path, $isi);
        config(['services.drunner.token_path' => $path]);

        return $path;
    }

    /** @return MockObject&DaemonManager */
    private function manajer(array $discovered)
    {
        $m = $this->createPartialMock(DaemonManager::class, [
            'discover', 'build', 'renderPlist', 'bootstrap', 'installedPlistSlugs',
        ]);
        $m->method('discover')->willReturn($discovered);
        $m->method('installedPlistSlugs')->willReturn([]);

        return $m;
    }

    public function test_slug_yang_dipegang_runner_tak_pernah_sampai_ke_plist(): void
    {
        $this->tokenPalsu();
        Http::fake([config('services.drunner.url').'/units' => Http::response([
            'unit' => [
                ['slug' => 'metrics', 'dikelola' => true],
                ['slug' => 'p2p', 'dikelola' => false],
            ],
        ]), config('services.drunner.url').'/reload' => Http::response('')]);

        $m = $this->manajer(['metrics' => ['program' => ['x']], 'p2p' => ['program' => ['y']]]);

        // Build TETAP jalan untuk keduanya: artefaknya masih harus ada, dan itu
        // satu-satunya bagian sync yang masih bermakna bagi unit runner.
        $m->expects($this->exactly(2))->method('build')->willReturn(false);

        $m->expects($this->once())->method('renderPlist')
            ->with('p2p', $this->anything(), $this->anything())
            ->willReturn(['path' => '/x', 'changed' => false]);
        $m->expects($this->once())->method('bootstrap')->with('p2p', $this->anything());

        $ringkas = $m->sync();

        $this->assertStringContainsString('plist dilewati', $ringkas['metrics']);
        $this->assertStringNotContainsString('plist dilewati', $ringkas['p2p']);
    }

    /**
     * Urutannya yang diuji, bukan cuma hasilnya.
     *
     * Paket yang BARU dipasang belum ada di daftar runner sampai runner diminta
     * membaca ulang manifest. Kalau PHP bertanya lebih dulu lalu menyimpulkan
     * slug itu bebas, ia menulis plist untuknya — dan sejak itu runner melihat
     * plist tersebut dan menolak menjalankannya selamanya. Daemon baru yang tak
     * pernah menyala, tanpa satu galat pun.
     */
    public function test_runner_disuruh_reload_sebelum_ditanya_siapa_memegang_apa(): void
    {
        $this->tokenPalsu();
        $urutan = [];
        Http::fake(function ($request) use (&$urutan) {
            $urutan[] = $request->method().' '.parse_url($request->url(), PHP_URL_PATH);

            return Http::response(['unit' => [['slug' => 'barusan-dipasang', 'dikelola' => true]]]);
        });

        $m = $this->manajer(['barusan-dipasang' => ['program' => ['x']]]);
        $m->method('build')->willReturn(true);
        $m->expects($this->never())->method('renderPlist');

        $ringkas = $m->sync();

        $this->assertSame(['POST /reload', 'GET /units'], $urutan);
        $this->assertStringContainsString('plist dilewati', $ringkas['barusan-dipasang']);
        // Build tetap jalan: artefaknya harus ada sebelum runner mencoba
        // menjalankannya.
        $this->assertStringContainsString('built', $ringkas['barusan-dipasang']);
    }

    public function test_runner_terpasang_tapi_diam_menghentikan_sync(): void
    {
        $this->tokenPalsu();
        Http::fake([config('services.drunner.url').'/*' => Http::response('', 500)]);

        $m = $this->manajer(['metrics' => ['program' => ['x']]]);
        $m->method('build')->willReturn(false);
        $m->expects($this->never())->method('renderPlist');

        // Diam-diam melanjutkan adalah persis bahaya yang gerbang ini tutup.
        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/abaikan-runner/');
        $m->sync();
    }

    public function test_pelarian_abaikan_runner_melanjutkan_tanpa_bertanya(): void
    {
        $this->tokenPalsu();
        Http::fake([config('services.drunner.url').'/*' => Http::response('', 500)]);

        $m = $this->manajer(['metrics' => ['program' => ['x']]]);
        $m->method('build')->willReturn(false);
        $m->expects($this->once())->method('renderPlist')->willReturn(['path' => '/x', 'changed' => false]);

        $m->sync(null, false, false, false, true);
    }

    public function test_mesin_tanpa_runner_dilayani_launchd_seperti_sebelumnya(): void
    {
        // Instalasi baru, CI, dan image Docker tak punya drunnerd sama sekali;
        // di sana launchd/Supervisor tetap satu-satunya yang menjalankan daemon.
        config(['services.drunner.token_path' => sys_get_temp_dir().'/drunner-uji-token-tak-ada-'.getmypid()]);
        Http::fake();

        $m = $this->manajer(['metrics' => ['program' => ['x']]]);
        $m->method('build')->willReturn(false);
        $m->expects($this->once())->method('renderPlist')->willReturn(['path' => '/x', 'changed' => false]);

        $m->sync();

        Http::assertNothingSent();
    }
}
