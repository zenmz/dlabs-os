<?php

namespace Tests\Feature;

use Tests\TestCase;

/** `--testsuite=Core` means "OS only" only if package tests do not live in `tests/`. */
class TestScopeConventionTest extends TestCase
{
    public function test_core_tests_do_not_test_package_code(): void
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
            'A test in core tests/ touches package-owned code. Test scope follows what is touched: '
            .'move it to plugins|widgets/{Name}/Tests/ so `composer test:core` '
            .'keeps meaning "OS only".'
        );
    }
}
