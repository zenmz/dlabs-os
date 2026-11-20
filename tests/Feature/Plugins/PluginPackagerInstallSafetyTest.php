<?php

namespace Tests\Feature\Plugins;

use App\Support\PluginPackager;
use RuntimeException;
use Tests\TestCase;
use ZipArchive;

/** Safety of the install path (`PluginPackager::import()`), exercised by really running installs. */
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

    /** Current zip shape: flat package content at the zip root. */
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

    /** LEGACY zip shape: backend/{Name}/ + frontend/ + flat daemon/, without manifest.backend. */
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

    public function test_normal_install_places_whole_package_in_one_folder(): void
    {
        $this->import($this->makePackage('ok.zip'));

        $this->assertFileExists($this->packagesDir.'/Foo/manifest.json');
        $this->assertFileExists($this->packagesDir.'/Foo/FooServiceProvider.php');
        $this->assertFileExists($this->packagesDir.'/Foo/frontend/index.js');
    }

    // Shipped packages use the legacy shape; rejecting it would break every package already sent elsewhere on kernel update.
    public function test_legacy_shape_zip_still_installs_and_is_flattened(): void
    {
        $this->import($this->makeLegacyPackage('legacy.zip'));

        $this->assertFileExists($this->packagesDir.'/Foo/manifest.json');
        $this->assertFileExists($this->packagesDir.'/Foo/FooServiceProvider.php');
        $this->assertFileExists($this->packagesDir.'/Foo/frontend/index.js');
        // legacy single daemon/ becomes daemon/{slug}, where {SOURCE} looks.
        $this->assertFileExists($this->packagesDir.'/Foo/daemon/foo/main.go');
        $this->assertDirectoryDoesNotExist($this->packagesDir.'/Foo/backend');
    }

    public function test_zip_with_path_traversal_is_rejected_before_touching_filesystem(): void
    {
        $zipPath = $this->makePackage('evil.zip', mutate: function (ZipArchive $zip) {
            $zip->addFromString('../../pwned.txt', 'lolos ke luar direktori');
        });

        try {
            $this->import($zipPath);
            $this->fail('A package with path traversal should be rejected.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('traversal', $e->getMessage());
        }

        $this->assertFileDoesNotExist($this->root.'/pwned.txt');
        $this->assertDirectoryDoesNotExist($this->packagesDir.'/Foo');
    }

    public function test_zip_with_absolute_path_is_rejected(): void
    {
        $zipPath = $this->makePackage('absolute.zip', mutate: function (ZipArchive $zip) {
            $zip->addFromString('/etc/passwd-ku', 'jangan');
        });

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/absolute/');

        $this->import($zipPath);
    }

    public function test_exceeded_max_kernel_is_rejected(): void
    {
        $zipPath = $this->makePackage('too-old.zip', ['compat' => ['max_kernel' => '0.9.0']]);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/kernel <= 0\.9\.0/');

        $this->import($zipPath, '1.0.0');
    }

    public function test_package_without_folder_name_is_rejected(): void
    {
        $zipPath = $this->root.'/anonim.zip';
        $zip = new ZipArchive;
        $zip->open($zipPath, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo']));
        $zip->addFromString('frontend/index.js', '// without backend and without manifest.backend');
        $zip->close();

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/folder name/');

        $this->import($zipPath);
    }

    // `manifest.backend` picks the destination folder and is controlled by the SENDER, while the zip entry check only sees file names.
    public function test_manifest_backend_with_traversal_is_rejected(): void
    {
        $zipPath = $this->makePackage('backend-jahat.zip', ['backend' => '../../app']);

        try {
            $this->import($zipPath);
            $this->fail('manifest.backend escaping the package directory should be rejected.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('invalid', $e->getMessage());
        }

        $this->assertDirectoryDoesNotExist(dirname($this->packagesDir).'/app');
    }

    /** A folder not matching the slug is a package posing as another. */
    public function test_manifest_backend_not_matching_slug_is_rejected(): void
    {
        $zipPath = $this->makePackage('menyamar.zip', ['slug' => 'foto-lucu', 'backend' => 'DChat']);

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/invalid/');

        $this->import($zipPath);
    }

    /** Hyphens and capitalisation do not count: `dmarket-order-approval` <-> `DMarketOrderApproval`. */
    public function test_studly_folder_from_hyphenated_slug_is_still_accepted(): void
    {
        $zipPath = $this->makePackage('berhubung.zip', ['slug' => 'foo-bar', 'backend' => 'FooBar']);

        $this->import($zipPath);

        $this->assertFileExists($this->packagesDir.'/FooBar/manifest.json');
    }

    public function test_incomplete_package_is_rejected_and_old_version_stays_intact(): void
    {
        $this->import($this->makePackage('v1.zip'));
        file_put_contents($this->packagesDir.'/Foo/PENANDA-LAMA.txt', 'versi lama');

        // manifest + backend only, WITHOUT frontend.
        $broken = $this->root.'/broken.zip';
        $zip = new ZipArchive;
        $zip->open($broken, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo', 'backend' => 'Foo']));
        $zip->addFromString('FooServiceProvider.php', '<?php // versi rusak');
        $zip->close();

        try {
            $this->import($broken);
            $this->fail('A package without frontend should fail.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('incomplete', $e->getMessage());
        }

        $this->assertFileExists($this->packagesDir.'/Foo/PENANDA-LAMA.txt');
        $this->assertFileExists($this->packagesDir.'/Foo/frontend/index.js');
    }

    // A failure AFTER the old package is touched leaves neither old nor new in place; the old one must be restored.
    public function test_failed_install_restores_old_version_intact(): void
    {
        // The failure here is simulated by revoking write permission via chmod, which has no
        // effect on directories under Windows — the test would "fail" because the install
        // succeeded, not because the rollback is broken.
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('chmod does not revoke directory write permission on Windows.');
        }

        $this->import($this->makePackage('v1.zip'));
        file_put_contents($this->packagesDir.'/Foo/PENANDA-LAMA.txt', 'versi lama');

        chmod($this->packagesDir, 0555);

        try {
            $this->import($this->makePackage('v2.zip'));
            $this->fail('Install should fail when the package directory is not writable.');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('cancelled', $e->getMessage());
        } finally {
            chmod($this->packagesDir, 0755);
        }

        $this->assertFileExists($this->packagesDir.'/Foo/PENANDA-LAMA.txt');
        $this->assertSame('versi lama', file_get_contents($this->packagesDir.'/Foo/PENANDA-LAMA.txt'));
        $this->assertSame([], glob($this->packagesDir.'/*.bak-*') ?: []);
    }

    public function test_leaves_no_backup_directory_after_successful_install(): void
    {
        $this->import($this->makePackage('v1.zip'));
        $this->import($this->makePackage('v2.zip'));

        $this->assertSame([], glob($this->packagesDir.'/*.bak-*') ?: []);
    }
}
