<?php

namespace Tests\Feature;

use App\Support\ProtectedPackage;
use Tests\TestCase;

/** Built-in packages ship to every node, non-core ones do not; references from the former to the latter fail silently on user machines. */
class CorePackageIsolationTest extends TestCase
{
    /** names of non-protected package folders in this tree */
    private function nonCore(): array
    {
        $nama = [];

        foreach (['plugins', 'widgets'] as $jenis) {
            foreach (glob(base_path($jenis).'/*', GLOB_ONLYDIR) ?: [] as $dir) {
                if (! ProtectedPackage::fromManifestPath($dir.'/manifest.json')) {
                    $nama[] = basename($dir);
                }
            }
        }

        return $nama;
    }

    /** PHP file paths owned by protected packages */
    private function berkasCore(): array
    {
        $berkas = [];

        foreach (['plugins', 'widgets'] as $jenis) {
            foreach (glob(base_path($jenis).'/*', GLOB_ONLYDIR) ?: [] as $dir) {
                if (! ProtectedPackage::fromManifestPath($dir.'/manifest.json')) {
                    continue;
                }

                foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($dir)) as $f) {
                    if ($f->isFile() && $f->getExtension() === 'php') {
                        $berkas[] = $f->getPathname();
                    }
                }
            }
        }

        return $berkas;
    }

    public function test_built_in_packages_do_not_reference_packages_that_do_not_ship(): void
    {
        $nonCore = $this->nonCore();

        if ($nonCore === []) {
            $this->markTestSkipped('This tree is already core: no non-core package to violate.');
        }

        $pelanggaran = [];

        foreach ($this->berkasCore() as $path) {
            // comments are skipped: naming another package in an explanation is not a dependency
            foreach (token_get_all((string) file_get_contents($path)) as $token) {
                if (is_array($token) && in_array($token[0], [T_COMMENT, T_DOC_COMMENT], true)) {
                    continue;
                }

                $teks = is_array($token) ? $token[1] : $token;

                foreach ($nonCore as $nama) {
                    if (str_contains($teks, 'App\\Plugins\\'.$nama) || str_contains($teks, 'App\\Widgets\\'.$nama)) {
                        $pelanggaran[] = str_replace(base_path().'/', '', $path)." -> {$nama}";
                    }
                }
            }
        }

        $this->assertSame([], array_values(array_unique($pelanggaran)));
    }
}
