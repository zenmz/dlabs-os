<?php

namespace Tests\Feature\Jobs;

use App\Jobs\RebuildAssetsJob;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Queue;
use Tests\TestCase;

/** A static helper named `queue()` collides with Dispatcher::dispatchToQueue(), which calls `$job->queue(...)`. */
class RebuildAssetsJobTest extends TestCase
{
    public function test_enqueue_queues_job_and_marks_status_before_worker_starts(): void
    {
        Queue::fake();
        Cache::forget(RebuildAssetsJob::CACHE_KEY);

        RebuildAssetsJob::enqueue('install plugin:contoh');

        Queue::assertPushed(RebuildAssetsJob::class, fn ($job) => $job->action === 'install plugin:contoh');

        $status = Cache::get(RebuildAssetsJob::CACHE_KEY);
        $this->assertSame('queued', $status['state']);
        $this->assertSame('install plugin:contoh', $status['action']);
    }

    public function test_must_not_have_a_method_named_queue(): void
    {
        // The framework hijacks that name.
        $this->assertFalse(
            method_exists(RebuildAssetsJob::class, 'queue'),
            'A `queue()` method on the job would be called by the Dispatcher with the queue connection, not our arguments.'
        );
    }
}
