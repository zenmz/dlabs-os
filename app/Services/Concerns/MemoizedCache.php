<?php

namespace App\Services\Concerns;

use Illuminate\Support\Facades\Cache;

trait MemoizedCache
{
    private array $memo = [];

    private function remember(string $memoKey, string $cacheKey, int $seconds, callable $callback): mixed
    {
        if (array_key_exists($memoKey, $this->memo)) {
            return $this->memo[$memoKey];
        }

        try {
            return $this->memo[$memoKey] = Cache::remember($cacheKey, now()->addSeconds($seconds), $callback);
        } catch (\Throwable) {
            return $this->memo[$memoKey] = $callback();
        }
    }

    protected function forgetMemo(?string $memoKey = null): void
    {
        if ($memoKey === null) {
            $this->memo = [];

            return;
        }
        unset($this->memo[$memoKey]);
    }
}
