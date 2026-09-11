<?php

namespace Tests\Feature\Plugins;

use App\Plugins\DSystem\Support\DSystemInventory;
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
            ->expectsOutputToContain('tidak terpasang')
            ->assertExitCode(1);
    }

    public function test_inventory_dsystem_menurunkan_removable_dari_flag(): void
    {
        // Paket kontrol dibuat sendiri, bukan dipinjam dari yang kebetulan terpasang:
        // instalasi core murni hanya memuat paket bawaan, dan di sana "ada satu yang
        // bisa dicopot" tak akan pernah benar lewat paket ambient.
        $kontrol = base_path('plugins/ZzUjiTakDilindungi');

        try {
            mkdir($kontrol.'/frontend', 0755, true);
            file_put_contents($kontrol.'/manifest.json', json_encode([
                'slug' => 'zz-uji-tak-dilindungi',
                'name' => 'Zz Uji Tak Dilindungi',
                'backend' => 'ZzUjiTakDilindungi',
                'description' => 'Paket kontrol milik ProtectedPackageTest.',
            ]));
            file_put_contents($kontrol.'/README.md', "# Paket kontrol uji\n");
            file_put_contents($kontrol.'/frontend/main.js', '// kontrol');

            $plugins = collect($this->app->make(DSystemInventory::class)->all()['plugins'])->keyBy('slug');

            $this->assertFalse($plugins['dmarket']['removable'], 'DMarket dilindungi — storefront adalah jalur pemulihan lisensi.');
            $this->assertFalse($plugins['dsystem']['removable'], 'DSystem dilindungi lewat manifest, bukan lagi lewat cek slug hardcoded.');

            // Kalau yang ini pun terbaca terkunci, gerbangnya menolak semua orang dan
            // dua assertion di atas tak membuktikan apa pun.
            $this->assertTrue(
                $plugins['zz-uji-tak-dilindungi']['removable'],
                'Manifest tanpa flag protected harus terbaca bisa dicopot.'
            );
        } finally {
            @unlink($kontrol.'/frontend/main.js');
            @rmdir($kontrol.'/frontend');
            @unlink($kontrol.'/manifest.json');
            @unlink($kontrol.'/README.md');
            @rmdir($kontrol);
        }
    }
}
