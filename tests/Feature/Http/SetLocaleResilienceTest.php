<?php

namespace Tests\Feature\Http;

use App\Http\Middleware\SetLocale;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\DB;
use Tests\TestCase;

class SetLocaleResilienceTest extends TestCase
{
    /**
     * Middleware ini dipasang GLOBAL, jadi kegagalan membaca Setting menjatuhkan
     * SETIAP request — bukan cuma yang peduli locale. Terjadi nyata: 13 test
     * kontrak-HTTP DWebEnv (sengaja tanpa RefreshDatabase, service-nya di-mock)
     * menjawab 500 dengan galat yang tak menyebut locale sama sekali.
     */
    public function test_tabel_settings_yang_tak_ada_tidak_menjatuhkan_request(): void
    {
        Cache::forget('setting.locale');
        DB::statement('DROP TABLE IF EXISTS settings');

        $response = (new SetLocale)->handle(
            Request::create('/uji-locale'),
            fn () => response('ok'),
        );

        $this->assertSame('ok', $response->getContent());
        $this->assertSame(config('app.locale'), app()->getLocale());
    }
}
