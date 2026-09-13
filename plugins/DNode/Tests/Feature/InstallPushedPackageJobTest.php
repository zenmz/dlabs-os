<?php

namespace App\Plugins\DNode\Tests\Feature;

use App\Plugins\DNode\Jobs\InstallPushedPackageJob;
use App\Plugins\DNode\Models\PushJob;
use App\Plugins\DNode\Support\DNodeException;
use App\Services\P2pService;
use App\Support\PluginPackager;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;
use Throwable;
use ZipArchive;

class InstallPushedPackageJobTest extends TestCase
{
    use RefreshDatabase;

    private const PEER = 'd5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c';

    private string $zipPath = '';

    protected function setUp(): void
    {
        parent::setUp();

        Http::preventStrayRequests();
        Http::fake(['*' => Http::response(['ok' => true])]);
    }

    protected function tearDown(): void
    {
        if ($this->zipPath !== '' && is_file($this->zipPath)) {
            unlink($this->zipPath);
        }

        parent::tearDown();
    }

    /** Bungkus paket nyata, lalu arahkan `blobPath()` ke berkas itu. */
    private function stageArtifact(string $packageDir): PushJob
    {
        $this->zipPath = tempnam(sys_get_temp_dir(), 'dnode-uji-').'.zip';
        app(PluginPackager::class)->export(base_path($packageDir), $this->zipPath);

        $sha = hash_file('sha256', $this->zipPath);

        $dir = dirname($this->zipPath);
        $target = $dir.'/'.$sha;
        copy($this->zipPath, $target);
        config(['p2p.blob_dir' => $dir]);

        return PushJob::create([
            'job_id' => 'JOB-PROTECTED',
            'direction' => PushJob::DIRECTION_INBOUND,
            'peer_endpoint_id' => self::PEER,
            'slug' => basename($packageDir) === 'DSystem' ? 'dsystem' : strtolower(basename($packageDir)),
            'type' => 'plugin',
            'artifact_sha256' => $sha,
            'size' => (int) filesize($this->zipPath),
            'state' => 'received',
        ]);
    }

    /**
     * Paket bawaan OS tak boleh ditimpa lewat kiriman antar-node. Yang ditukar bukan
     * cuma fitur: DNode sendiri adalah gerbangnya, jadi menerima timpaan berarti
     * memberi node lain jalan mengganti gerbangnya sendiri.
     */
    public function test_paket_protected_ditolak_dan_job_ditandai_gagal(): void
    {
        $job = $this->stageArtifact('plugins/DSystem');

        try {
            (new InstallPushedPackageJob($job->job_id))->handle(app(P2pService::class), app(PluginPackager::class));
            $this->fail('paket protected seharusnya ditolak');
        } catch (DNodeException $e) {
            $this->assertSame('dnode::errors.protected_package', $e->key);
        }

        $job->refresh();
        $this->assertSame('failed', $job->state);
        $this->assertSame(__('dnode::errors.protected_package'), (string) $job->reason);

        // Tetap terpasang & tak tersentuh.
        $this->assertFileExists(base_path('plugins/DSystem/manifest.json'));
    }

    /**
     * Flag `protected` di dalam zip dikuasai pengirim. Yang menentukan harus manifest
     * yang SUDAH terpasang di mesin ini, kalau tidak kiriman ber-slug `dchat` tanpa
     * flag itu menimpa DChat.
     */
    public function test_kiriman_yang_menyamar_jadi_paket_protected_ditolak(): void
    {
        $this->zipPath = tempnam(sys_get_temp_dir(), 'dnode-samar-').'.zip';

        $zip = new ZipArchive;
        $zip->open($this->zipPath, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'dchat', 'name' => 'DChat', 'backend' => 'DChat']));
        $zip->addFromString('frontend/main.js', '// pengganti');
        $zip->close();

        $sha = hash_file('sha256', $this->zipPath);
        $dir = dirname($this->zipPath);
        copy($this->zipPath, $dir.'/'.$sha);
        config(['p2p.blob_dir' => $dir]);

        $job = PushJob::create([
            'job_id' => 'JOB-SAMAR',
            'direction' => PushJob::DIRECTION_INBOUND,
            'peer_endpoint_id' => self::PEER,
            'slug' => 'dchat',
            'type' => 'plugin',
            'artifact_sha256' => $sha,
            'size' => (int) filesize($this->zipPath),
            'state' => 'received',
        ]);

        try {
            (new InstallPushedPackageJob($job->job_id))->handle(app(P2pService::class), app(PluginPackager::class));
            $this->fail('paket yang menyamar jadi paket protected seharusnya ditolak');
        } catch (DNodeException $e) {
            $this->assertSame('dnode::errors.protected_package', $e->key);
        }

        $this->assertSame('failed', $job->refresh()->state);
        $this->assertStringContainsString('"protected": true', (string) file_get_contents(base_path('plugins/DChat/manifest.json')));

        @unlink($dir.'/'.$sha);
    }

    public function test_sha256_yang_tak_cocok_menggagalkan_sebelum_zip_dibuka(): void
    {
        $job = $this->stageArtifact('plugins/DSystem');

        $palsu = str_repeat('ab', 32);
        copy(config('p2p.blob_dir').'/'.$job->artifact_sha256, config('p2p.blob_dir').'/'.$palsu);
        $job->forceFill(['artifact_sha256' => $palsu])->save();

        try {
            (new InstallPushedPackageJob($job->job_id))->handle(app(P2pService::class), app(PluginPackager::class));
            $this->fail('artefak dengan sha256 salah seharusnya ditolak');
        } catch (Throwable $e) {
            $this->assertStringContainsString('sha256', $e->getMessage());
        }

        $this->assertSame('failed', $job->refresh()->state);

        @unlink(config('p2p.blob_dir').'/'.$palsu);
    }

    public function test_job_yang_sudah_tuntas_tidak_dikerjakan_ulang(): void
    {
        $job = $this->stageArtifact('plugins/DSystem');
        $job->forceFill(['state' => 'done'])->save();

        (new InstallPushedPackageJob($job->job_id))->handle(app(P2pService::class), app(PluginPackager::class));

        $this->assertSame('done', $job->refresh()->state);
    }
}
