<?php

namespace Tests\Feature\Plugins;

use App\Support\PluginPackager;
use Tests\TestCase;
use ZipArchive;

/** A package folder is a clone of its own repo, so export() must never ship `.git/` and similar. */
class PluginPackagerExportTest extends TestCase
{
    private string $root;

    protected function setUp(): void
    {
        parent::setUp();

        $this->root = sys_get_temp_dir().'/packager-export-'.uniqid();
        mkdir($this->root.'/Foo/frontend', 0755, true);
        mkdir($this->root.'/Foo/.git/objects', 0755, true);
        mkdir($this->root.'/Foo/frontend/node_modules/svelte', 0755, true);

        file_put_contents($this->root.'/Foo/manifest.json', json_encode(['slug' => 'foo', 'name' => 'Foo', 'backend' => 'Foo']));
        file_put_contents($this->root.'/Foo/README.md', '# Foo');
        file_put_contents($this->root.'/Foo/.gitignore', "/node_modules\n");
        file_put_contents($this->root.'/Foo/frontend/main.js', '// main');
        file_put_contents($this->root.'/Foo/.git/config', '[core]');
        file_put_contents($this->root.'/Foo/.git/objects/abc', 'blob');
        file_put_contents($this->root.'/Foo/frontend/node_modules/svelte/index.js', '// dep');
        file_put_contents($this->root.'/Foo/.DS_Store', 'junk');
    }

    protected function tearDown(): void
    {
        $this->rmrf($this->root);

        parent::tearDown();
    }

    private function rmrf(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }
        foreach (scandir($dir) ?: [] as $entry) {
            if ($entry === '.' || $entry === '..') {
                continue;
            }
            $path = $dir.'/'.$entry;
            is_dir($path) ? $this->rmrf($path) : unlink($path);
        }
        rmdir($dir);
    }

    /** @return array<int, string> */
    private function exportEntries(): array
    {
        $zipPath = $this->root.'/foo.zip';
        (new PluginPackager)->export($this->root.'/Foo', $zipPath);

        $zip = new ZipArchive;
        $zip->open($zipPath);
        $entries = [];
        for ($i = 0; $i < $zip->numFiles; $i++) {
            $entries[] = $zip->getNameIndex($i);
        }
        $zip->close();

        return $entries;
    }

    public function test_git_node_modules_and_ds_store_are_excluded(): void
    {
        $entries = $this->exportEntries();

        foreach ($entries as $entry) {
            // Per segment, not substring: `.gitignore` is legitimate package content.
            $segmen = explode('/', rtrim($entry, '/'));

            foreach (['.git', 'node_modules', '.DS_Store'] as $terlarang) {
                $this->assertNotContains($terlarang, $segmen, "Entry \"{$entry}\" membawa {$terlarang} ke dalam paket yang dikirim.");
            }
        }
    }

    public function test_legitimate_package_content_stays_intact(): void
    {
        $entries = $this->exportEntries();

        foreach (['manifest.json', 'README.md', '.gitignore', 'frontend/main.js'] as $wajib) {
            $this->assertContains($wajib, $entries, "Berkas paket \"{$wajib}\" hilang dari zip.");
        }
    }
}
