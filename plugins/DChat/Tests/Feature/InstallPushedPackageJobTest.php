<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Plugins\DChat\Jobs\InstallPushedPackageJob;
use App\Plugins\DChat\Models\PackageJob;
use App\Plugins\DChat\Support\DChatException;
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

    /** Package a real package, then point `blobPath()` at that file. */
    private function stageArtifact(string $packageDir): PackageJob
    {
        $this->zipPath = tempnam(sys_get_temp_dir(), 'dchat-uji-').'.zip';
        app(PluginPackager::class)->export(base_path($packageDir), $this->zipPath);

        $sha = hash_file('sha256', $this->zipPath);

        $dir = dirname($this->zipPath);
        $target = $dir.'/'.$sha;
        copy($this->zipPath, $target);
        config(['p2p.blob_dir' => $dir]);

        return PackageJob::create([
            'job_id' => 'JOB-PROTECTED',
            'direction' => PackageJob::DIRECTION_INBOUND,
            'peer_endpoint_id' => self::PEER,
            'slug' => basename($packageDir) === 'DSystem' ? 'dsystem' : strtolower(basename($packageDir)),
            'type' => 'plugin',
            'artifact_sha256' => $sha,
            'size' => (int) filesize($this->zipPath),
            'state' => 'received',
        ]);
    }

    /** OS built-in packages must not be overwritten via node-to-node transfer. */
    public function test_protected_package_is_rejected_and_job_marked_failed(): void
    {
        $job = $this->stageArtifact('plugins/DSystem');

        try {
            (new InstallPushedPackageJob($job->job_id))->handle(app(P2pService::class), app(PluginPackager::class));
            $this->fail('paket protected seharusnya ditolak');
        } catch (DChatException $e) {
            $this->assertSame('dchat::errors.protected_package', $e->key);
        }

        $job->refresh();
        $this->assertSame('failed', $job->state);
        $this->assertSame(__('dchat::errors.protected_package'), (string) $job->reason);

        // Still installed and untouched.
        $this->assertFileExists(base_path('plugins/DSystem/manifest.json'));
    }

    /** The zip's `protected` flag is sender-controlled; the installed manifest decides. */
    public function test_transfer_disguised_as_protected_package_is_rejected(): void
    {
        $this->zipPath = tempnam(sys_get_temp_dir(), 'dchat-samar-').'.zip';

        $zip = new ZipArchive;
        $zip->open($this->zipPath, ZipArchive::CREATE | ZipArchive::OVERWRITE);
        $zip->addFromString('manifest.json', json_encode(['slug' => 'dchat', 'name' => 'DChat', 'backend' => 'DChat']));
        $zip->addFromString('frontend/main.js', '// pengganti');
        $zip->close();

        $sha = hash_file('sha256', $this->zipPath);
        $dir = dirname($this->zipPath);
        copy($this->zipPath, $dir.'/'.$sha);
        config(['p2p.blob_dir' => $dir]);

        $job = PackageJob::create([
            'job_id' => 'JOB-SAMAR',
            'direction' => PackageJob::DIRECTION_INBOUND,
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
        } catch (DChatException $e) {
            $this->assertSame('dchat::errors.protected_package', $e->key);
        }

        $this->assertSame('failed', $job->refresh()->state);
        $this->assertStringContainsString('"protected": true', (string) file_get_contents(base_path('plugins/DChat/manifest.json')));

        @unlink($dir.'/'.$sha);
    }

    public function test_sha256_mismatch_fails_before_zip_is_opened(): void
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

    public function test_finished_job_is_not_run_again(): void
    {
        $job = $this->stageArtifact('plugins/DSystem');
        $job->forceFill(['state' => 'done'])->save();

        (new InstallPushedPackageJob($job->job_id))->handle(app(P2pService::class), app(PluginPackager::class));

        $this->assertSame('done', $job->refresh()->state);
    }
}
