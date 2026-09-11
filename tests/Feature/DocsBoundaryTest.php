<?php

namespace Tests\Feature;

use Tests\TestCase;

/**
 * Penegak aturan "docs mirror boundary kode" (lihat docs/00-naming-convention.md):
 * kernel/platform docs TAK boleh mengenumerasi plugin/widget konkret; katalog = filesystem
 * manifest + README paket. Test ini mekanis supaya sesi berikutnya tak diam-diam
 * mengembalikan enumerasi (yang cepat basi).
 */
class DocsBoundaryTest extends TestCase
{
    public function test_setiap_paket_plugin_punya_readme(): void
    {
        foreach (glob(base_path('plugins/*/manifest.json')) as $manifest) {
            $dir = dirname($manifest);
            $this->assertFileExists(
                "{$dir}/README.md",
                'Paket plugin '.basename($dir).' wajib punya README.md (dokumen paket, ikut plugin:pack). '
                .'Katalog plugin = filesystem + README paket, bukan tabel di docs kernel.'
            );
        }
    }

    public function test_setiap_paket_widget_punya_readme(): void
    {
        foreach (glob(base_path('widgets/*/manifest.json')) as $manifest) {
            $dir = dirname($manifest);
            $this->assertFileExists(
                "{$dir}/README.md",
                'Paket widget '.basename($dir).' wajib punya README.md (dokumen paket, ikut widget:pack).'
            );
        }
    }

    public function test_kernel_docs_tidak_mengenumerasi_plugin_widget_konkret(): void
    {
        // Penanda tabel enumerasi lama yang sudah dibongkar — kalau muncul lagi berarti
        // ada yang mengembalikan katalog konkret ke dalam dokumen kontrak platform.
        $banned = [
            'Contoh plugin yang sudah ada',
            '## Widget bawaan',
        ];

        foreach (glob(base_path('docs/00-reference/50-workspace/*.md')) as $doc) {
            $content = file_get_contents($doc);
            foreach ($banned as $marker) {
                $this->assertStringNotContainsString(
                    $marker,
                    $content,
                    basename($doc).' memuat penanda enumerasi terlarang "'.$marker.'". '
                    .'Kernel docs = kontrak platform; katalog plugin/widget di filesystem + README paket '
                    .'(lihat docs/00-naming-convention.md).'
                );
            }
        }
    }
}
