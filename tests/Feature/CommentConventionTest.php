<?php

namespace Tests\Feature;

use Symfony\Component\Finder\Finder;
use Tests\TestCase;

/**
 * Penegak "Konvensi komentar kode" (lihat CLAUDE.md): komentar naratif-histori
 * (tanggal sesi debugging + kata kerja "ditemukan/terbukti/ketahuan/dulu/dst" di
 * baris yang sama) dilarang. Heuristiknya sengaja sempit — cuma menangkap co-occurrence
 * tanggal ISO + kata kerja naratif dalam satu baris — supaya rendah false-positive
 * (kata "dulu"/"sebelumnya" sendirian sering berarti "duluan", bukan histori).
 *
 * plugins/DMigrasi/daemon/dmigrasi/ dikecualikan: paket itu punya konvensi sendiri
 * (plugins/DMigrasi/daemon/dmigrasi/CLAUDE.md) yang sengaja menulis mekanisme bug pakai gaya ini.
 */
class CommentConventionTest extends TestCase
{
    public function test_tidak_ada_komentar_naratif_bertanggal_di_luar_dmigrasi(): void
    {
        $triggerWords = implode('|', [
            'ditemukan', 'terbukti', 'ketahuan', 'terverifikasi', 'verified',
            'koreksi', 'bugfix', 'fixed:', 'dulu', 'sebelumnya', 'diperbaiki',
            'dipisah', 'dipecah', 'sejak', 'menggantikan', 'digantikan',
        ]);

        $pattern = '/(?:(20\d{2}-\d{2}-\d{2})[^\n]{0,60}\b(?:'.$triggerWords.')\b'
            .'|\b(?:'.$triggerWords.')\b[^\n]{0,60}(20\d{2}-\d{2}-\d{2}))/iu';

        $finder = (new Finder)
            ->files()
            ->in([
                base_path('app'),
                base_path('plugins'),
                base_path('widgets'),
                base_path('resources/js'),
                base_path('config'),
                base_path('database'),
                base_path('packages'),
                base_path('routes'),
                base_path('tests'),
                base_path('daemons'),
            ])
            ->exclude(['dmigrasi'])
            ->name(['*.php', '*.js', '*.svelte', '*.ts', '*.go', '*.py', '*.rs']);

        $violations = [];

        foreach ($finder as $file) {
            $lines = explode("\n", $file->getContents());
            foreach ($lines as $i => $line) {
                if (preg_match($pattern, $line)) {
                    $violations[] = $file->getRelativePathname().':'.($i + 1).' — '.trim($line);
                }
            }
        }

        $this->assertEmpty(
            $violations,
            "Komentar naratif-histori ditemukan (lihat CLAUDE.md § Konvensi komentar kode):\n"
            .implode("\n", $violations)
            ."\n\nRiwayat perubahan tempatnya di git log/commit message, bukan di komentar kode. "
            .'Pangkas framing histori, pertahankan WHY teknis yang masih relevan.'
        );
    }
}
