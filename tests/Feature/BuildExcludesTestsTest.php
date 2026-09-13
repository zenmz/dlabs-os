<?php

namespace Tests\Feature;

use Tests\TestCase;

/**
 * Pengetesan milik lingkungan lokal; build image hanya membungkus hasil. Aturan ini
 * berlaku de facto sejak awal tapi tak ada yang menjaganya — satu `RUN php artisan test`
 * yang diselipkan ke Dockerfile tak akan ditolak apa pun kecuali oleh berkas ini.
 */
class BuildExcludesTestsTest extends TestCase
{
    private const PERINTAH_UJI = [
        'artisan test',
        'composer test',
        'vendor/bin/pest',
        'phpunit',
        'go test',
        'cargo test',
        'npm test',
        'npm run test',
        'vitest',
    ];

    /** @return list<string> path berkas yang menyusun jalur build image */
    private function berkasJalurBuild(): array
    {
        $path = array_merge(
            [base_path('Dockerfile'), base_path('.deploy/build-docker.sh')],
            glob(base_path('.deploy/docker/*')) ?: [],
            glob(base_path('.gitea/workflows/*.yml')) ?: [],
        );

        // Dokumentasi di samping berkas build boleh menyebut perintah test; yang dijaga
        // di sini apa yang benar-benar dieksekusi.
        return array_values(array_filter(
            $path,
            fn (string $p) => is_file($p) && ! str_ends_with($p, '.md'),
        ));
    }

    public function test_jalur_build_image_tak_menjalankan_test(): void
    {
        $pelanggaran = [];

        foreach ($this->berkasJalurBuild() as $path) {
            $baris = explode("\n", (string) file_get_contents($path));

            foreach ($baris as $no => $isi) {
                if (preg_match('/^\s*[#\/]/', $isi)) {
                    continue;
                }

                foreach (self::PERINTAH_UJI as $perintah) {
                    if (stripos($isi, $perintah) !== false) {
                        $pelanggaran[] = str_replace(base_path().'/', '', $path).':'.($no + 1)." -> {$perintah}";
                    }
                }
            }
        }

        $this->assertSame([], $pelanggaran, 'Build image tak boleh menjalankan test: pengetesan hanya di lingkungan lokal, image cuma membungkus hasil. Pemeriksaan komposisi artefak (mis. `ls` paket di image) boleh, suite tidak.');
    }

    public function test_pohon_test_tak_ikut_ke_konteks_build(): void
    {
        $baris = array_map('trim', explode("\n", (string) file_get_contents(base_path('.dockerignore'))));

        $this->assertContains('tests', $baris, '.dockerignore wajib mengecualikan `tests` — tanpa itu pohon test ikut menyeberang ke image.');
    }

    public function test_dependency_dev_tak_dipasang_di_image(): void
    {
        $dockerfile = (string) file_get_contents(base_path('Dockerfile'));

        $this->assertMatchesRegularExpression(
            '/composer install[^\n]*--no-dev/',
            $dockerfile,
            'Image dibangun tanpa dependency dev (pest/phpunit tak boleh ada di dalamnya).',
        );
    }
}
