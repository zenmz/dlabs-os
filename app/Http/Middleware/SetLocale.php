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

    // Cache::remember (bukan static var) supaya ganti locale lewat
    // desktop-preferences kepakai dalam ≤60 detik tanpa perlu restart proses
    // Octane — static var akan macet sampai worker itu direstart.
    private function resolveLocale(): string
    {
        return $this->remember('locale', 'setting.locale', 60, function () {
            try {
                $value = Setting::where('key', 'locale')->value('value');
            } catch (Throwable) {
                // Middleware ini dipasang GLOBAL, jadi kegagalan bacanya menjatuhkan
                // setiap request — bukan cuma yang peduli locale. Itu terjadi nyata:
                // tabel belum ada (test kontrak-HTTP yang sengaja tanpa
                // RefreshDatabase, instalasi yang migrasinya belum jalan) membuat
                // seluruh endpoint menjawab 500 dengan galat yang tak menyebut locale.
                // Locale bawaan selalu jawaban yang aman.
                return config('app.locale');
            }

            return is_string($value) && $value !== '' ? $value : config('app.locale');
        });
    }
}
