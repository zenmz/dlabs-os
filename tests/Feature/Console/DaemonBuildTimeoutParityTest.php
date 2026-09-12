<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Tests\TestCase;

/**
 * Tenggat build ditegakkan dua kali: PHP saat `daemon:sync`/`daemon:build`, dan Go
 * saat drunnerd membangun sendiri. Angka yang berbeda berarti satu sisi menyerah
 * duluan pada daemon yang sama, dan gejalanya menyesatkan — build "gagal" di satu
 * jalur, sukses di jalur lain, tanpa ada yang menyebut tenggat sebagai sebabnya.
 */
class DaemonBuildTimeoutParityTest extends TestCase
{
    public function test_tenggat_build_php_dan_go_sama(): void
    {
        $go = base_path('daemons/drunner/bangun/bangun.go');
        $this->assertFileExists($go);

        $cocok = preg_match(
            '/const\s+TenggatPerPerintah\s*=\s*(\d+)\s*\*\s*time\.Second/',
            file_get_contents($go),
            $m,
        );

        $this->assertSame(1, $cocok, 'TenggatPerPerintah tak terbaca di bangun.go — kalau bentuknya berubah, perbarui juga penjaga ini.');
        $this->assertSame(
            DaemonManager::BUILD_TIMEOUT_SECONDS,
            (int) $m[1],
            'Tenggat build PHP dan Go harus sama; menggeser salah satunya membuat dua jalur build menyerah di titik berbeda.'
        );
    }
}
