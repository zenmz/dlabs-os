<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Plugins\DChat\Support\NodeCapabilities;
use App\Support\PluginLifecycle;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class NodeCapabilitiesTest extends TestCase
{
    use RefreshDatabase;

    public function test_melaporkan_seluruh_kunci_yang_dijanjikan(): void
    {
        $caps = NodeCapabilities::current();

        $this->assertArrayHasKey('kernel_version', $caps);
        $this->assertIsBool($caps['frontend_build']);
        $this->assertIsBool($caps['daemon_runner']);
        $this->assertSame(PHP_OS_FAMILY, $caps['os']);
    }

    /**
     * `sh` ADA di tiap sistem POSIX dan selalu berada di dalam buildPath (yang
     * mengakhiri daftarnya dengan /usr/bin:/bin). Test ini yang menangkap kelas bug
     * sesungguhnya: implementasi lama memakai `command -v`, padahal `command` adalah
     * builtin shell sementara Process::run([...]) berjalan TANPA shell — macOS
     * kebetulan punya /usr/bin/command sebagai executable sungguhan, Debian tidak,
     * jadi jawabannya SELALU false di Linux dan node core mengiklankan dirinya tak
     * bisa membangun frontend padahal npm ada di dalamnya.
     */
    public function test_menemukan_binary_yang_pasti_ada_dan_menolak_yang_tak_ada(): void
    {
        $temu = new \ReflectionMethod(NodeCapabilities::class, 'hasExecutable');

        $this->assertTrue($temu->invoke(null, 'sh'), 'sh tak ketemu — deteksi bergantung pada binary luar yang tak ada di semua OS');
        $this->assertFalse($temu->invoke(null, 'binary-yang-pasti-tak-ada-'.uniqid()));
    }

    /** Nama ber-slash bukan "binary di PATH" — menolaknya menutup pencarian di luar PATH. */
    public function test_nama_ber_slash_ditolak(): void
    {
        $temu = new \ReflectionMethod(NodeCapabilities::class, 'hasExecutable');

        $this->assertFalse($temu->invoke(null, '/bin/sh'));
        $this->assertFalse($temu->invoke(null, '../bin/sh'));
    }

    /**
     * Deteksi toolchain TIDAK boleh bergantung pada PATH proses.
     *
     * Worker Octane/queue di macOS lahir dari launchd, yang PATH-nya tak memuat nvm.
     * Kalau deteksi ikut PATH itu, mesin yang sanggup membangun frontend mengiklankan
     * dirinya tak sanggup — dan node lain menolak mengirimi paket berjendela yang
     * sebenarnya bisa ia pasang. Terbukti nyata sekali: host melaporkan
     * `frontend_build: false` padahal npm terpasang.
     */
    public function test_deteksi_toolchain_tak_bergantung_pada_path_proses(): void
    {
        $adaNpm = str_contains(
            (string) shell_exec('PATH='.escapeshellarg(app(PluginLifecycle::class)->buildPath()).' command -v npm 2>/dev/null'),
            'npm'
        );

        if (! $adaNpm) {
            $this->markTestSkipped('npm tak terjangkau lewat PluginLifecycle::buildPath() di mesin ini.');
        }

        $pathAsli = getenv('PATH');

        try {
            putenv('PATH=');

            $this->assertTrue(
                NodeCapabilities::current()['frontend_build'],
                'frontend_build ikut PATH proses — seharusnya memakai PluginLifecycle::buildPath()',
            );
        } finally {
            putenv('PATH='.$pathAsli);
        }
    }
}
