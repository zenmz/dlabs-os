<?php

namespace Tests\Feature\Http;

use App\Http\Middleware\SetLocale;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\DB;
use Tests\TestCase;

class SetLocaleResilienceTest extends TestCase
{
    // The middleware is global, so a Setting read failure would otherwise 500 every request.
    public function test_missing_settings_table_does_not_fail_the_request(): void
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
