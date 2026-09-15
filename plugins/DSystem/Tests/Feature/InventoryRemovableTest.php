<?php

namespace App\Plugins\DSystem\Tests\Feature;

use App\Plugins\DSystem\Support\DSystemInventory;
use Tests\TestCase;

/**
 * `removable` di inventory diturunkan dari flag manifest `"protected": true`, bukan dari
 * cek slug hardcoded. Penjaga sisi core-nya (perintah `plugin:uninstall` benar-benar menolak)
 * ada di `tests/Feature/Plugins/ProtectedPackageTest.php`.
 */
class InventoryRemovableTest extends TestCase
{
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
