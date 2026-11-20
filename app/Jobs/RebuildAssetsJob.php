<?php

namespace App\Jobs;

use App\Support\PluginLifecycle;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;
use Illuminate\Support\Facades\Cache;

/** Async UI path for plugin/widget rebuild; writes progress to CACHE_KEY, polled by the controller. */
class RebuildAssetsJob implements ShouldQueue
{
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;

    public const CACHE_KEY = 'workspace.rebuild';

    public int $timeout = 900;

    public function __construct(public string $action = 'apply') {}

    // Not named `queue()`: Bus\Dispatcher calls `$job->queue()` on jobs that define it.
    public static function enqueue(string $action): void
    {
        Cache::put(self::CACHE_KEY, [
            'state' => 'queued',
            'step' => 'Waiting for worker…',
            'index' => 0,
            'total' => app(PluginLifecycle::class)->stepCount(),
            'action' => $action,
            'log' => null,
            'ts' => now()->toDateTimeString(),
        ], now()->addMinutes(30));

        self::dispatch($action);
    }

    public function handle(PluginLifecycle $lifecycle): void
    {
        $lifecycle->rebuild(function (string $state, string $label, int $index, int $total, ?string $log): void {
            $this->putStatus($state, $label, $index, $total, $log);
        });
    }

    private function putStatus(string $state, string $step, int $index, int $total, ?string $log = null): void
    {
        Cache::put(self::CACHE_KEY, [
            'state' => $state,          // queued | running | done | failed
            'step' => $step,
            'index' => $index,
            'total' => $total,
            'action' => $this->action,
            'log' => $log,
            'ts' => now()->toDateTimeString(),
        ], now()->addMinutes(30));
    }
}
