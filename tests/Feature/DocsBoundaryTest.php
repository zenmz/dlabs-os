<?php

namespace Tests\Feature;

use Tests\TestCase;

/** Enforces the "docs mirror the code boundary" rule: kernel docs must not enumerate concrete plugins/widgets. */
class DocsBoundaryTest extends TestCase
{
    public function test_every_plugin_package_has_readme(): void
    {
        foreach (glob(base_path('plugins/*/manifest.json')) as $manifest) {
            $dir = dirname($manifest);
            $this->assertFileExists(
                "{$dir}/README.md",
                'Plugin package '.basename($dir).' must have a README.md (package document, ships with plugin:pack). '
                .'The plugin catalog is the filesystem + package README, not a table in kernel docs.'
            );
        }
    }

    public function test_every_widget_package_has_readme(): void
    {
        foreach (glob(base_path('widgets/*/manifest.json')) as $manifest) {
            $dir = dirname($manifest);
            $this->assertFileExists(
                "{$dir}/README.md",
                'Widget package '.basename($dir).' must have a README.md (package document, ships with widget:pack).'
            );
        }
    }

    /** @return list<string> all markdown files under docs/, recursive */
    private function docFiles(): array
    {
        $files = [];

        foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator(base_path('docs'))) as $f) {
            if ($f->isFile() && $f->getExtension() === 'md') {
                $files[] = $f->getPathname();
            }
        }

        return $files;
    }

    public function test_core_docs_do_not_contain_package_classes(): void
    {
        foreach ($this->docFiles() as $doc) {
            preg_match_all('/App\\\\(?:Plugins|Widgets)\\\\[A-Za-z]+/', file_get_contents($doc), $matches);

            $this->assertSame(
                [],
                array_values(array_unique($matches[0])),
                str_replace(base_path().'/', '', $doc).' mentions a package-owned class. '
                .'Core docs hold only the platform contract; package domain knowledge lives '
                .'in plugins|widgets/{Name}/docs/, so link there instead.'
            );
        }
    }

    public function test_core_docs_do_not_point_to_package_code_files(): void
    {
        // links to package README/docs are the recommended pattern; pointing at their CODE files is not
        foreach ($this->docFiles() as $doc) {
            preg_match_all(
                '#\b(?:plugins|widgets)/[A-Za-z]+/(?!docs/|README\.md)[A-Za-z0-9_./-]*\.(?:php|svelte|js|go|rs|py)(?![A-Za-z0-9])#',
                file_get_contents($doc),
                $matches
            );

            $this->assertSame(
                [],
                array_values(array_unique($matches[0])),
                str_replace(base_path().'/', '', $doc).' points at a package code file. '
                .'Point at the package README or docs/ instead.'
            );
        }
    }

    public function test_kernel_docs_do_not_enumerate_concrete_plugins_widgets(): void
    {
        // markers of the old, dismantled enumeration tables; their return means a concrete catalog crept back in
        $banned = [
            'Existing plugin examples',
            '## Built-in widgets',
        ];

        foreach (glob(base_path('docs/00-reference/50-workspace/*.md')) as $doc) {
            $content = file_get_contents($doc);
            foreach ($banned as $marker) {
                $this->assertStringNotContainsString(
                    $marker,
                    $content,
                    basename($doc).' contains forbidden enumeration marker "'.$marker.'". '
                    .'Kernel docs hold the platform contract; the plugin/widget catalog is the filesystem + package README '
                    .'(see docs/00-naming-convention.md).'
                );
            }
        }
    }
}
