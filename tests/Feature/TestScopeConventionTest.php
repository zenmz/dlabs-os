<?php

namespace Tests\Feature;

use Tests\TestCase;

/**
 * Penegak ADR-039. `--testsuite=Core` hanya berarti "OS saja" kalau test paket benar-benar
 * tak tinggal di `tests/`; sebelum berkas ini, batasnya cuma konvensi — dan tiga test milik
 * widget sempat hidup di sini tanpa ada yang merah.
 */
class TestScopeConventionTest extends TestCase
{
    public function test_tests_inti_tidak_menguji_kode_milik_paket(): void
    {
        $pelanggar = [];

        foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator(base_path('tests'))) as $f) {
            if (! $f->isFile() || $f->getExtension() !== 'php') {
                continue;
            }

            preg_match_all('/App\\\\(?:Plugins|Widgets)\\\\[A-Za-z]+/', file_get_contents($f->getPathname()), $cocok);

            if ($cocok[0] !== []) {
                $pelanggar[str_replace(base_path().'/', '', $f->getPathname())] = array_values(array_unique($cocok[0]));
            }
        }

        $this->assertSame(
            [],
            $pelanggar,
            'Test di tests/ core menyentuh kode milik paket. Lingkup test mengikuti yang disentuh '
            .'(ADR-039): pindahkan ke plugins|widgets/{Nama}/Tests/ supaya `composer test:core` '
            .'tetap berarti "OS saja".'
        );
    }
}
