<?php

namespace App\Http\Middleware;

use App\Models\Setting;
use App\Services\Concerns\MemoizedCache;
use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;
use Throwable;

class SetLocale
{
    use MemoizedCache;

    public function handle(Request $request, Closure $next): Response
    {
        app()->setLocale($this->resolveLocale());

        return $next($request);
    }

    // Cache::remember rather than a static var so a locale change applies within 60s without an Octane restart.
    private function resolveLocale(): string
    {
        return $this->remember('locale', 'setting.locale', 60, function () {
            try {
                $value = Setting::where('key', 'locale')->value('value');
            } catch (Throwable) {
                // Global middleware: a failed read must fall back to the default locale instead of 500ing every request.
                return config('app.locale');
            }

            return is_string($value) && $value !== '' ? $value : config('app.locale');
        });
    }
}
