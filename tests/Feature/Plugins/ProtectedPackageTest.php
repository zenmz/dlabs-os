<?php

namespace Tests\Feature\Plugins;

use Tests\TestCase;

/**
 * Flag manifest `"protected": true` benar-benar menghalangi pencopotan.
 *
 * Sebelum ini flag tersebut sudah tertulis di manifest DMarket dkk tanpa ada yang
 * membacanya — satu-satunya larangan nyata adalah cek hardcoded untuk slug
 * `dsystem`. Kriteria G7b "DMarket protected tetap dapat dibuka pada core
 * restricted mode" berdiri di atas asumsi DMarket tak bisa hilang; kalau
 * storefront-nya bisa dicopot, tak ada jalan membeli/memulihkan lisensi dari
 * dalam sistem.
 *
 * Diuji lewat command sungguhan (bukan membaca kode) karena yang penting justru
 * urutannya: penolakan harus terjadi SEBELUM migrasi di-rollback atau file
 * dihapus.
 */
class ProtectedPackageTest extends TestCase
{
    public function test_plugin_protected_tak_bisa_dicopot_walau_force(): void
    {
        $this->artisan('plugin:uninstall', ['slug' => 'dmarket', '--force' => true])
            ->assertExitCode(1);

        // Bukan sekadar exit code: paketnya harus masih utuh di tempatnya.
        $this->assertFileExists(base_path('plugins/DMarket/manifest.json'));
        $this->assertDirectoryExists(base_path('plugins/DMarket/frontend'));
    }

    public function test_plugin_biasa_tak_ikut_terkunci(): void
    {
        // Slug yang tak terpasang → gagal karena "tidak terpasang", BUKAN karena
        // dilindungi. Membuktikan gerbangnya tidak menolak semua orang.
        $this->artisan('plugin:uninstall', ['slug' => 'plugin-yang-tak-pernah-ada', '--force' => true])
            ->expectsOutputToContain('is not installed')
            ->assertExitCode(1);
    }
}
