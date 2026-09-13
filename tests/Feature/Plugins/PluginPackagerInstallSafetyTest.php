<?php

namespace Tests\Feature\Plugins;

use App\Support\PluginPackager;
use RuntimeException;
use Tests\TestCase;
use ZipArchive;

/**
 * Keamanan jalur install paket (`PluginPackager::import()`) — dipakai
 * `plugin:install`, `widget:install`, DSystem, dan `package:install` DMarket, jadi
 * paket yang datang dari jaringan lewat sini juga.
 *
 * Gate G7b menuntut "interrupted install rollback" dan penolakan paket yang
 * dimodifikasi; dua-duanya diuji dengan benar-benar menjalankan install, bukan
 * dengan membaca kode.
 */
class PluginPackagerInstallSafetyTest extends TestCase
{
    private string $root;

    private string $packagesDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->root = sys_get_temp_dir().'/packager-safety-'.uniqid();
        $this->packagesDir = $this->root.'/packages';
        mkdir($this->packagesDir, 0755, true);
    }

    protected function tearDown(): void
    {
        @chmod($this->packagesDir, 0755);
        $this->rmrf($this->root);

        parent::tearDown();
    }

    private function rmrf(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }
        foreach (scandir($dir) ?: [] as $entry) {
            if ($entry === '.' || $entry === '..') {
                continue;
            }
            $path = $dir.'/'.$entry;
            is_dir($path) ? $this->rmrf($path) : unlink($path);
        }
        rmdir($dir);
    }

    /** Zip bentuk sekarang: isi paket datar di akar zip. */
    private function makePackage(string $name, array $manifest = [], ?callable $mutate = null): string
    {
        $path = $this->root.'/'.$name;
        $zip = new ZipArchive;
        $zip->open($path, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode([...['slug' => 'foo', 'name' => 'Foo', 'backend' => 'Foo'], ...$manifest]));
        $zip->addFromString('FooServiceProvider.php', '<?php // versi baru');
        $zip->addFromString('frontend/index.js', '// versi baru');
        if ($mutate) {
            $mutate($zip);
        }
        $zip->close();

        return $path;
    }

    /** Zip bentuk LAMA: backend/{Nama}/ + frontend/ + daemon/ datar, tanpa manifest.backend. */
    private function makeLegacyPackage(string $name): string
    {
        $path = $this->root.'/'.$name;
        $zip = new ZipArchive;
        $zip->open($path, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo']));
        $zip->addFromString('backend/Foo/FooServiceProvider.php', '<?php // bentuk lama');
        $zip->addFromString('frontend/index.js', '// bentuk lama');
        $zip->addFromString('daemon/main.go', '// daemon bentuk lama');
        $zip->close();

        return $path;
    }

    private function import(string $zipPath, ?string $kernelVersion = '1.0.0'): array
    {
        return (new PluginPackager)->import($zipPath, $this->packagesDir, force: true, requireBackend: true, kernelVersion: $kernelVersion);
    }

    public function test_install_normal_menaruh_seluruh_paket_di_satu_folder(): void
    {
        $this->import($this->makePackage('ok.zip'));

        $this->assertFileExists($this->packagesDir.'/Foo/manifest.json');
        $this->assertFileExists($this->packagesDir.'/Foo/FooServiceProvider.php');
        $this->assertFileExists($this->packagesDir.'/Foo/frontend/index.js');
    }

    /**
     * Paket yang sudah beredar memakai bentuk lama. Kalau bentuk itu ditolak, tiap
     * paket yang pernah dikirim ke instalasi lain mati begitu kernel di-update.
     */
    public function test_zip_bentuk_lama_tetap_terpasang_dan_ikut_diratakan(): void
    {
        $this->import($this->makeLegacyPackage('legacy.zip'));

        $this->assertFileExists($this->packagesDir.'/Foo/manifest.json');
        $this->assertFileExists($this->packagesDir.'/Foo/FooServiceProvider.php');
        $this->assertFileExists($this->packagesDir.'/Foo/frontend/index.js');
        // daemon/ lama tunggal turun jadi daemon/{slug} — letak yang dicari {SOURCE}.
        $this->assertFileExists($this->packagesDir.'/Foo/daemon/foo/main.go');
        $this->assertDirectoryDoesNotExist($this->packagesDir.'/Foo/backend');
    }

    public function test_zip_dengan_path_traversal_ditolak_sebelum_menyentuh_filesystem(): void
    {
        $zipPath = $this->makePackage('evil.zip', mutate: function (ZipArchive $zip) {
            $zip->addFromString('../../pwned.txt', 'lolos ke luar direktori');
        });

        try {
            $this->import($zipPath);
            $this->fail('Paket dengan path traversal seharusnya ditolak.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('traversal', $e->getMessage());
        }

        $this->assertFileDoesNotExist($this->root.'/pwned.txt');
        $this->assertDirectoryDoesNotExist($this->packagesDir.'/Foo');
    }

    public function test_zip_dengan_path_absolut_ditolak(): void
    {
        $zipPath = $this->makePackage('absolute.zip', mutate: function (ZipArchive $zip) {
            $zip->addFromString('/etc/passwd-ku', 'jangan');
        });

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/absolut/');

        $this->import($zipPath);
    }

    public function test_max_kernel_terlampaui_ditolak(): void
    {
        $zipPath = $this->makePackage('too-old.zip', ['compat' => ['max_kernel' => '0.9.0']]);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/kernel <= 0\.9\.0/');

        $this->import($zipPath, '1.0.0');
    }

    public function test_paket_tanpa_nama_folder_ditolak(): void
    {
        $zipPath = $this->root.'/anonim.zip';
        $zip = new ZipArchive;
        $zip->open($zipPath, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo']));
        $zip->addFromString('frontend/index.js', '// tanpa backend & tanpa manifest.backend');
        $zip->close();

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/nama foldernya/');

        $this->import($zipPath);
    }

    /**
     * `manifest.backend` menentukan folder tujuan dan dikuasai PENGIRIM, sementara
     * pemeriksaan entry zip cuma melihat nama berkas di dalamnya.
     */
    public function test_manifest_backend_dengan_traversal_ditolak(): void
    {
        $zipPath = $this->makePackage('backend-jahat.zip', ['backend' => '../../app']);

        try {
            $this->import($zipPath);
            $this->fail('manifest.backend yang keluar dari direktori paket seharusnya ditolak.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('tidak sah', $e->getMessage());
        }

        $this->assertDirectoryDoesNotExist(dirname($this->packagesDir).'/app');
    }

    /** Folder yang tak sesuai slug = paket yang menyamar jadi paket lain. */
    public function test_manifest_backend_yang_tak_sesuai_slug_ditolak(): void
    {
        $zipPath = $this->makePackage('menyamar.zip', ['slug' => 'foto-lucu', 'backend' => 'DChat']);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/tidak sah/');

        $this->import($zipPath);
    }

    /** Tanda hubung & kapitalisasi tak dihitung: `dmarket-order-approval` ↔ `DMarketOrderApproval`. */
    public function test_folder_studly_dari_slug_bertanda_hubung_tetap_diterima(): void
    {
        $zipPath = $this->makePackage('berhubung.zip', ['slug' => 'foo-bar', 'backend' => 'FooBar']);

        $this->import($zipPath);

        $this->assertFileExists($this->packagesDir.'/FooBar/manifest.json');
    }

    public function test_paket_tak_lengkap_ditolak_dan_versi_lama_tetap_utuh(): void
    {
        $this->import($this->makePackage('v1.zip'));
        file_put_contents($this->packagesDir.'/Foo/PENANDA-LAMA.txt', 'versi lama');

        // manifest + backend saja, TANPA frontend.
        $broken = $this->root.'/broken.zip';
        $zip = new ZipArchive;
        $zip->open($broken, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo', 'backend' => 'Foo']));
        $zip->addFromString('FooServiceProvider.php', '<?php // versi rusak');
        $zip->close();

        try {
            $this->import($broken);
            $this->fail('Paket tanpa frontend seharusnya gagal.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('tidak lengkap', $e->getMessage());
        }

        $this->assertFileExists($this->packagesDir.'/Foo/PENANDA-LAMA.txt');
        $this->assertFileExists($this->packagesDir.'/Foo/frontend/index.js');
    }

    /**
     * Install yang gagal SETELAH paket lama disentuh adalah titik yang dulu
     * menghancurkan instalasi: yang lama sudah hilang, yang baru belum masuk.
     */
    public function test_install_gagal_mengembalikan_versi_lama_utuh(): void
    {
        // The failure here is simulated by revoking write permission via chmod, which has no
        // effect on directories under Windows — the test would "fail" because the install
        // succeeded, not because the rollback is broken.
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('chmod tak mencabut izin tulis direktori di Windows.');
        }

        $this->import($this->makePackage('v1.zip'));
        file_put_contents($this->packagesDir.'/Foo/PENANDA-LAMA.txt', 'versi lama');

        chmod($this->packagesDir, 0555);

        try {
            $this->import($this->makePackage('v2.zip'));
            $this->fail('Install seharusnya gagal saat direktori paket tak bisa ditulis.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('dibatalkan', $e->getMessage());
        } finally {
            chmod($this->packagesDir, 0755);
        }

        $this->assertFileExists($this->packagesDir.'/Foo/PENANDA-LAMA.txt');
        $this->assertSame('versi lama', file_get_contents($this->packagesDir.'/Foo/PENANDA-LAMA.txt'));
        $this->assertSame([], glob($this->packagesDir.'/*.bak-*') ?: []);
    }

    public function test_tak_meninggalkan_direktori_cadangan_setelah_install_sukses(): void
    {
        $this->import($this->makePackage('v1.zip'));
        $this->import($this->makePackage('v2.zip'));

        $this->assertSame([], glob($this->packagesDir.'/*.bak-*') ?: []);
    }
}
