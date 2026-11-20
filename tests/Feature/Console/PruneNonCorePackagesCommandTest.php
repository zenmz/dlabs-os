<?php

namespace Tests\Feature\Console;

use Illuminate\Support\Facades\File;
use Tests\TestCase;

/**
 * Penanda tunggal paket bawaan adalah `"protected": true` (ADR-119/338). Yang
 * dijaga di sini: pemangkasan image core tetap turunan penanda itu, bukan daftar
 * nama yang bisa basi diam-diam seperti daftar daemon di Dockerfile dulu.
 */
class PruneNonCorePackagesCommandTest extends TestCase
{
    private string $akar;

    protected function setUp(): void
    {
        parent::setUp();

        // setBasePath sekalian memindahkan storagePath ke bawah akar sementara —
        // itu yang membuat asersi storage/daemons di sini tak menyentuh storage mesin.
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

    public function test_paket_protected_bertahan_dan_sisanya_dibuang(): void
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

    public function test_manifest_hilang_atau_rusak_ikut_dibuang_dan_dilaporkan(): void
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

    public function test_dry_run_melaporkan_tanpa_menyentuh_disk(): void
    {
        $this->paket('plugins', 'DMigrasi', '{"slug":"dmigrasi"}');

        $this->artisan('package:prune-noncore', ['--dry-run' => true])
            ->expectsOutputToContain('plugins/DMigrasi')
            ->assertSuccessful();

        $this->assertTrue($this->ada('plugins', 'DMigrasi'));
    }

    public function test_pohon_yang_sudah_core_tidak_melaporkan_apa_apa(): void
    {
        $this->paket('plugins', 'DMarket', '{"slug":"dmarket","protected":true}');

        $this->artisan('package:prune-noncore')
            ->expectsOutputToContain('already core')
            ->assertSuccessful();

        $this->assertTrue($this->ada('plugins', 'DMarket'));
    }

    public function test_artefak_daemon_paket_non_core_ikut_dibuang(): void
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
        $this->assertTrue(is_dir(storage_path('daemons/metrics')), 'Artefak daemon paket bawaan tak boleh ikut terbuang.');
    }
}
