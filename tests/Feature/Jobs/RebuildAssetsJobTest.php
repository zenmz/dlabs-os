<?php

namespace Tests\Feature\Jobs;

use App\Jobs\RebuildAssetsJob;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Queue;
use Tests\TestCase;

/**
 * Penjaga atas satu jebakan yang sudah pernah menggigit: helper statisnya SEMPAT
 * bernama `queue()`, dan `Illuminate\Bus\Dispatcher::dispatchToQueue()` memanggil
 * `$job->queue($connection, $job)` kalau job punya method bernama itu — jadi
 * framework menimpa panggilan kita dan meledak "Argument #1 must be of type
 * string, DatabaseQueue given". Suite lama hijau sepenuhnya; yang menemukannya
 * uji hidup lintas-host.
 */
class RebuildAssetsJobTest extends TestCase
{
    public function test_enqueue_mengantre_job_dan_menandai_status_sebelum_worker_mulai(): void
    {
        Queue::fake();
        Cache::forget(RebuildAssetsJob::CACHE_KEY);

        RebuildAssetsJob::enqueue('install plugin:contoh');

        Queue::assertPushed(RebuildAssetsJob::class, fn ($job) => $job->action === 'install plugin:contoh');

        $status = Cache::get(RebuildAssetsJob::CACHE_KEY);
        $this->assertSame('queued', $status['state']);
        $this->assertSame('install plugin:contoh', $status['action']);
    }

    public function test_tak_boleh_punya_method_bernama_queue(): void
    {
        // Bukan gaya-gayaan: nama itu direbut framework (lihat docblock kelas).
        $this->assertFalse(
            method_exists(RebuildAssetsJob::class, 'queue'),
            'Method `queue()` di job akan dipanggil Dispatcher dengan argumen queue, bukan argumen kita.'
        );
    }
}
