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

    /** @return list<string> seluruh berkas markdown di docs/, rekursif */
    private function berkasDocs(): array
    {
        $berkas = [];

        foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator(base_path('docs'))) as $f) {
            if ($f->isFile() && $f->getExtension() === 'md') {
                $berkas[] = $f->getPathname();
            }
        }

        return $berkas;
    }

    public function test_docs_core_tidak_memuat_kelas_milik_paket(): void
    {
        foreach ($this->berkasDocs() as $doc) {
            // ADR.md dikecualikan: register keputusan justru harus bisa menyebut pola yang DITOLAK
            // ("import kelas paket lain") — melarangnya membuat alasan penolakan itu hilang.
            if (basename($doc) === 'ADR.md') {
                continue;
            }

            preg_match_all('/App\\\\(?:Plugins|Widgets)\\\\[A-Za-z]+/', file_get_contents($doc), $cocok);

            $this->assertSame(
                [],
                array_values(array_unique($cocok[0])),
                str_replace(base_path().'/', '', $doc).' menyebut kelas milik paket. '
                .'docs/ core cuma memuat kontrak platform (ADR-047); pengetahuan domain paket tinggal '
                .'di plugins|widgets/{Nama}/docs/ — di sini cukup satu tautan ke sana.'
            );
        }
    }

    public function test_docs_core_tidak_menunjuk_berkas_kode_milik_paket(): void
    {
        // Tautan ke README/docs paket justru pola yang dianjurkan 00-naming-convention.md;
        // yang dilarang adalah menunjuk berkas KODE-nya, karena itu tanda isinya ikut disalin.
        foreach ($this->berkasDocs() as $doc) {
            // ADR.md dikecualikan dengan alasan yang sama seperti di atas: kolom rujukannya
            // memang menunjuk berkas tempat keputusan itu hidup.
            if (basename($doc) === 'ADR.md') {
                continue;
            }

            preg_match_all(
                '#\b(?:plugins|widgets)/[A-Za-z]+/(?!docs/|README\.md)[A-Za-z0-9_./-]*\.(?:php|svelte|js|go|rs|py)(?![A-Za-z0-9])#',
                file_get_contents($doc),
                $cocok
            );

            $this->assertSame(
                [],
                array_values(array_unique($cocok[0])),
                str_replace(base_path().'/', '', $doc).' menunjuk berkas kode milik paket. '
                .'Tunjuk README atau docs/ paketnya, bukan berkas kodenya (ADR-047).'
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
