<?php

namespace Tests\Feature;

use Tests\TestCase;

/** Testing belongs to the local environment; the image build only packages the result. */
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

    /** paths of the files that make up the image build path */
    private function berkasJalurBuild(): array
    {
        $path = array_merge(
            [base_path('Dockerfile'), base_path('.deploy/build-docker.sh')],
            glob(base_path('.deploy/docker/*')) ?: [],
            glob(base_path('.gitea/workflows/build-*.yml')) ?: [],
        );

        // docs next to build files may mention test commands; only what is executed matters
        return array_values(array_filter(
            $path,
            fn (string $p) => is_file($p) && ! str_ends_with($p, '.md'),
        ));
    }

    public function test_image_build_path_does_not_run_tests(): void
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

        $this->assertSame([], $pelanggaran, 'The image build must not run tests: testing is local, the image only packages the result. Checking artifact composition (e.g. `ls` of packages in the image) is fine, the suite is not.');
    }

    public function test_tree_is_excluded_from_build_context(): void
    {
        $baris = array_map('trim', explode("\n", (string) file_get_contents(base_path('.dockerignore'))));

        $this->assertContains('tests', $baris, '.dockerignore must exclude `tests`, otherwise the test tree crosses into the image.');
    }

    public function test_dev_dependencies_are_not_installed_in_image(): void
    {
        $dockerfile = (string) file_get_contents(base_path('Dockerfile'));

        $this->assertMatchesRegularExpression(
            '/composer install[^\n]*--no-dev/',
            $dockerfile,
            'The image is built without dev dependencies (pest/phpunit must not be in it).',
        );
    }
}
