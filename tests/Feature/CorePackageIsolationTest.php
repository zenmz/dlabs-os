<?php

namespace Tests\Feature;

use App\Support\ProtectedPackage;
use Tests\TestCase;

/**
 * Paket bawaan terkirim ke setiap node; paket non-core tidak (ADR-016). Rujukan
 * dari yang pertama ke yang kedua gagal senyap sampai jalurnya benar-benar
 * terlewati di mesin pemakai — `LicenseBundleMailboxListener` sempat membaca
 * konstanta milik DMarketIssuance di luar blok try, jadi satu frame mailbox
 * lisensi cukup untuk menjatuhkan `p2p:listen` di node biasa.
 */
class CorePackageIsolationTest extends TestCase
{
    /** @return list<string> nama folder paket non-protected yang ada di pohon ini */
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

    /** @return list<string> path file PHP milik paket protected */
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

    public function test_paket_bawaan_tak_merujuk_paket_yang_tak_ikut_terkirim(): void
    {
        $nonCore = $this->nonCore();

        if ($nonCore === []) {
            $this->markTestSkipped('Pohon ini sudah core — tak ada paket non-core untuk dilanggar.');
        }

        $pelanggaran = [];

        foreach ($this->berkasCore() as $path) {
            // Komentar dilewati: menyebut nama paket lain di penjelasan bukan ketergantungan.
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
