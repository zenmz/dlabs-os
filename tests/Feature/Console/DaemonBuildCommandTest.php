<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use PHPUnit\Framework\MockObject\MockObject;
use RuntimeException;
use Tests\TestCase;

/**
 * `daemon:build` adalah satu-satunya yang menentukan daemon mana yang masuk image
 * Docker. Sebelum ada perintah ini daftarnya disalin tangan ke Dockerfile, dan dua
 * kali basi tanpa ada yang tahu: daemon yang pindah ke dalam paketnya tetap dicari
 * di daemons/, dan daemon paket custom tetap dibangun di image core yang tak
 * mengirim paketnya. Yang dijaga di sini: daftar itu tetap turunan discover(),
 * bukan salinan yang bisa menyimpang.
 */
class DaemonBuildCommandTest extends TestCase
{
    /** @return MockObject&DaemonManager */
    private function manajer(array $discovered, array $hasilBuild = [])
    {
        $m = $this->createPartialMock(DaemonManager::class, ['discover', 'build']);
        $m->method('discover')->willReturn($discovered);
        $m->method('build')->willReturnCallback(
            fn (string $slug) => $hasilBuild[$slug] ?? true
        );
        $this->app->instance(DaemonManager::class, $m);

        return $m;
    }

    public function test_membangun_setiap_slug_yang_dideklarasikan_manifest(): void
    {
        $this->manajer([
            'p2p' => ['build' => ['cargo build --release']],
            'metricsd' => ['build' => ['go build .']],
            'aichatd' => ['build' => ['python3 -m venv .venv']],
        ]);

        $this->artisan('daemon:build')
            ->expectsOutputToContain('p2p')
            ->expectsOutputToContain('metricsd')
            ->expectsOutputToContain('aichatd')
            ->assertSuccessful();
    }

    public function test_unit_tanpa_langkah_build_dilaporkan_dilewati_bukan_gagal(): void
    {
        // Unit oneshot (mis. penjadwal DProject yang menjalankan `php artisan`) tak
        // punya artefak untuk dibangun. Kalau ia dianggap galat, SATU unit seperti itu
        // menggagalkan seluruh build image.
        $this->manajer(
            ['dproject-oneshot' => ['program' => ['php', 'artisan', 'x']]],
            ['dproject-oneshot' => false],
        );

        $this->artisan('daemon:build')
            ->expectsOutputToContain('dilewati')
            ->assertSuccessful();
    }

    public function test_slug_yang_tak_dideklarasikan_ditolak(): void
    {
        $this->manajer(['p2p' => ['build' => ['cargo build --release']]]);

        $this->artisan('daemon:build', ['--slug' => ['tak-ada']])
            ->expectsOutputToContain('tak-ada')
            ->assertFailed();
    }

    public function test_build_yang_gagal_menghentikan_perintah(): void
    {
        $m = $this->createPartialMock(DaemonManager::class, ['discover', 'build']);
        $m->method('discover')->willReturn(['p2p' => ['build' => ['cargo build --release']]]);
        $m->method('build')->willThrowException(new RuntimeException('Build daemon "p2p" gagal'));
        $this->app->instance(DaemonManager::class, $m);

        $this->artisan('daemon:build')
            ->expectsOutputToContain('gagal')
            ->assertFailed();
    }
}
