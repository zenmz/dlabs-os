<?php

namespace App\Jobs;

use App\Support\PluginLifecycle;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;
use Illuminate\Support\Facades\Cache;

/**
 * Jalur UI (async) untuk menerapkan perubahan setelah install/uninstall widget/plugin.
 * Wrapper tipis: orkestrasi sebenarnya ada di service core App\Support\PluginLifecycle —
 * jalur CLI (plugin/widget:install/uninstall) memakai service yang SAMA, jadi satu code path.
 *
 * Peran khusus job ini cuma yang UI-spesifik: berjalan async lewat queue worker (launchd)
 * supaya request HTTP tak terblok (npm run build bisa ~10-30s), dan menulis status ke Cache
 * key CACHE_KEY (driver file) yang di-poll controller untuk progress bar.
 *
 * Tinggal di CORE, bukan di dalam satu plugin tertentu, supaya semua plugin yang
 * antre rebuild (DSystem, DMarket, dst.) berbagi job yang sama: dua plugin lewat dua job
 * berbeda berarti dua kunci status yang saling menutupi di layar. Satu kunci, satu
 * implementasi.
 */
class RebuildAssetsJob implements ShouldQueue
{
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;

    public const CACHE_KEY = 'workspace.rebuild';

    public int $timeout = 900;

    public function __construct(public string $action = 'apply') {}

    /**
     * Tandai antre segera supaya UI menampilkan status sebelum worker mulai.
     *
     * NAMANYA BUKAN `queue()`. `Illuminate\Bus\Dispatcher::dispatchToQueue()`
     * memanggil `$job->queue($connection, $job)` kalau job punya method bernama
     * itu — method statis kita akan tertimpa panggilan framework dan meledak
     * dengan "Argument #1 must be of type string, DatabaseQueue given". Ketahuan
     * hanya lewat uji hidup, bukan dari suite.
     */
    public static function enqueue(string $action): void
    {
        Cache::put(self::CACHE_KEY, [
            'state' => 'queued',
            'step' => 'Menunggu worker…',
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
