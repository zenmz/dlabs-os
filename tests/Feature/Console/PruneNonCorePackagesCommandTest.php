<?php

namespace Tests\Feature\Console;

use Illuminate\Support\Facades\File;
use Tests\TestCase;

/** The image pruning must stay derived from the `"protected": true` marker, not a name list that can go stale. */
class PruneNonCorePackagesCommandTest extends TestCase
{
    private string $akar;

    protected function setUp(): void
    {
        parent::setUp();

        // setBasePath also moves storagePath under the temp root, so storage/daemons assertions never touch the real machine.
        $this->akar = sys_get_temp_dir().'/prune-noncore-'.bin2hex(random_bytes(6));
        $this->app->setBasePath($this->akar);

        $this->assertStringStartsWith($this->akar, storage_path());
    }

    protected function tearDown(): void
    {
        File::deleteDirectory($this->akar);

        parent::tearDown();
    }

    private function paket(string $jenis, string $nama, ?string $manifest): void
    {
        $dir = "{$this->akar}/{$jenis}/{$nama}";
        File::ensureDirectoryExists($dir);
        File::put($dir.'/isi.txt', 'x');

        if ($manifest !== null) {
            File::put($dir.'/manifest.json', $manifest);
        }
    }

    private function ada(string $jenis, string $nama): bool
    {
        return is_dir("{$this->akar}/{$jenis}/{$nama}");
    }

    public function test_protected_package_survives_and_the_rest_is_removed(): void
    {
        $this->paket('plugins', 'DMarket', '{"slug":"dmarket","protected":true}');
        $this->paket('plugins', 'DMigrasi', '{"slug":"dmigrasi"}');
        $this->paket('widgets', 'Metrics', '{"slug":"metrics","protected":true}');
        $this->paket('widgets', 'Cuaca', '{"slug":"cuaca","protected":false}');

        $this->artisan('package:prune-noncore')
            ->expectsOutputToContain('plugins/DMigrasi')
            ->expectsOutputToContain('widgets/Cuaca')
            ->assertSuccessful();

        $this->assertTrue($this->ada('plugins', 'DMarket'));
        $this->assertTrue($this->ada('widgets', 'Metrics'));
        $this->assertFalse($this->ada('plugins', 'DMigrasi'));
        $this->assertFalse($this->ada('widgets', 'Cuaca'));
    }

    public function test_missing_or_broken_manifest_is_removed_and_reported(): void
    {
        $this->paket('plugins', 'TanpaManifest', null);
        $this->paket('plugins', 'ManifestRusak', '{ bukan json');

        $this->artisan('package:prune-noncore')
            ->expectsOutputToContain('plugins/TanpaManifest')
            ->expectsOutputToContain('plugins/ManifestRusak')
            ->assertSuccessful();

        $this->assertFalse($this->ada('plugins', 'TanpaManifest'));
        $this->assertFalse($this->ada('plugins', 'ManifestRusak'));
    }

    public function test_dry_run_reports_without_touching_disk(): void
    {
        $this->paket('plugins', 'DMigrasi', '{"slug":"dmigrasi"}');

        $this->artisan('package:prune-noncore', ['--dry-run' => true])
            ->expectsOutputToContain('plugins/DMigrasi')
            ->assertSuccessful();

        $this->assertTrue($this->ada('plugins', 'DMigrasi'));
    }

    public function test_tree_already_core_reports_nothing(): void
    {
        $this->paket('plugins', 'DMarket', '{"slug":"dmarket","protected":true}');

        $this->artisan('package:prune-noncore')
            ->expectsOutputToContain('already core')
            ->assertSuccessful();

        $this->assertTrue($this->ada('plugins', 'DMarket'));
    }

    public function test_non_core_package_daemon_artifacts_are_removed(): void
    {
        $this->paket('plugins', 'DCode', '{"slug":"dcode","daemon":{"program":"termd"},"daemons":[{"name":"dcode-agent"}]}');
        $this->paket('widgets', 'Metrics', '{"slug":"metrics","protected":true,"daemon":{"program":"metricsd"}}');

        foreach (['dcode', 'dcode-agent', 'metrics'] as $slug) {
            File::ensureDirectoryExists(storage_path("daemons/{$slug}"));
            File::put(storage_path("daemons/{$slug}/artefak"), 'x');
        }

        $this->artisan('package:prune-noncore')->assertSuccessful();

        $this->assertFalse(is_dir(storage_path('daemons/dcode')));
        $this->assertFalse(is_dir(storage_path('daemons/dcode-agent')));
        $this->assertTrue(is_dir(storage_path('daemons/metrics')), 'Built-in package daemon artifacts must not be removed.');
    }
}
