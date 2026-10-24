<?php

namespace Tests\Feature\Http;

use App\Models\Setting;
use Closure;
use Illuminate\Contracts\Http\Kernel as HttpKernel;
use Illuminate\Foundation\Http\Middleware\VerifyCsrfToken;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Request;
use Illuminate\Routing\Route as RouteDefinition;
use Illuminate\Support\Facades\Route;
use Tests\TestCase;

class BrowserOriginCoverageTest extends TestCase
{
    use RefreshDatabase;

    private const HOST = 'server.test:5758';

    /** @return array{checked: int, missing: list<string>, tokenRoutes: list<string>} */
    private function auditApiRoutes(): array
    {
        $checked = 0;
        $missing = [];
        $tokenRoutes = [];

        foreach (Route::getRoutes() as $route) {
            if (! str_starts_with($route->uri(), 'api/')) {
                continue;
            }

            $label = implode('|', $route->methods()).' '.$route->uri();

            if ($this->guardedByToken($route)) {
                $tokenRoutes[] = $label;

                continue;
            }

            $checked++;

            if (! in_array('browser.origin', $route->gatherMiddleware(), true)) {
                $missing[] = $label;
            }
        }

        return ['checked' => $checked, 'missing' => $missing, 'tokenRoutes' => $tokenRoutes];
    }

    // Kontrak rute non-browser (10-plugins.md): gerbangnya middleware token milik pemanggil, dikenali dari nama kelas berakhiran `Token` di luar framework.
    private function guardedByToken(RouteDefinition $route): bool
    {
        $aliases = app(HttpKernel::class)->getMiddlewareAliases() + app('router')->getMiddleware();

        foreach ($route->gatherMiddleware() as $middleware) {
            if (! is_string($middleware)) {
                continue;
            }

            $name = strtok($middleware, ':');
            $class = $aliases[$name] ?? $name;

            if (is_string($class) && class_exists($class) && ! str_starts_with($class, 'Illuminate\\')
                && str_ends_with(class_basename($class), 'Token')) {
                return true;
            }
        }

        return false;
    }

    public function test_setiap_rute_api_terdaftar_memasang_penjaga_asal_kecuali_rute_token(): void
    {
        $audit = $this->auditApiRoutes();

        $this->assertGreaterThan(0, $audit['checked']);
        $this->assertSame([], $audit['missing'], 'Rute api/* tanpa `browser.origin` (ADR-125): pasang di grup prefix-nya, '
            .'atau bila dipanggil daemon/agent, lindungi dengan middleware token (kelas berakhiran `Token`).');
    }

    public function test_pengecualian_hanya_untuk_middleware_token_di_luar_framework(): void
    {
        Route::middleware(ProbeAgentToken::class)->get('api/__probe/token', fn () => 'ok');
        Route::middleware('mcp.token')->get('api/__probe/alias-token', fn () => 'ok');
        Route::middleware(VerifyCsrfToken::class)->get('api/__probe/csrf', fn () => 'ok');
        Route::middleware('throttle:8,1')->get('api/__probe/bare', fn () => 'ok');
        Route::middleware('browser.origin')->get('api/__probe/guarded', fn () => 'ok');
        app('router')->getRoutes()->refreshNameLookups();

        $audit = $this->auditApiRoutes();

        $this->assertContains('GET|HEAD api/__probe/token', $audit['tokenRoutes']);
        $this->assertContains('GET|HEAD api/__probe/alias-token', $audit['tokenRoutes']);
        $this->assertContains('GET|HEAD api/__probe/csrf', $audit['missing']);
        $this->assertContains('GET|HEAD api/__probe/bare', $audit['missing']);
        $this->assertNotContains('GET|HEAD api/__probe/guarded', $audit['missing']);
        $this->assertNotContains('GET|HEAD api/__probe/guarded', $audit['tokenRoutes']);
    }

    public function test_form_lintas_situs_ke_rute_inti_ditolak_sebelum_handler(): void
    {
        $this->call('POST', 'http://'.self::HOST.'/api/onboarding/complete', ['displayName' => 'Penyerang'], [], [], [
            'HTTP_ORIGIN' => 'http://evil.example',
            'CONTENT_TYPE' => 'application/x-www-form-urlencoded',
        ])->assertForbidden();

        $this->assertNull(Setting::where('key', 'onboarding_completed')->value('value'));
    }

    public function test_baca_lintas_situs_ke_rute_inti_ditolak(): void
    {
        $this->call('GET', 'http://'.self::HOST.'/api/p2p/contacts', [], [], [], [
            'HTTP_ORIGIN' => 'http://evil.example',
        ])->assertForbidden();
    }

    public function test_fetch_same_origin_lewat_http_non_localhost_tetap_lolos(): void
    {
        $this->call('PUT', 'http://'.self::HOST.'/api/dock-order', [], [], [], [
            'HTTP_ORIGIN' => 'http://'.self::HOST,
            'CONTENT_TYPE' => 'application/json',
        ], json_encode(['order' => []]))->assertSuccessful();
    }

    public function test_cors_tak_membuka_origin_mana_pun_untuk_api(): void
    {
        $preflight = $this->call('OPTIONS', 'http://'.self::HOST.'/api/dock-order', [], [], [], [
            'HTTP_ORIGIN' => 'http://evil.example',
            'HTTP_ACCESS_CONTROL_REQUEST_METHOD' => 'PUT',
            'HTTP_ACCESS_CONTROL_REQUEST_HEADERS' => 'content-type',
        ]);

        $this->assertFalse($preflight->headers->has('Access-Control-Allow-Origin'));

        $simple = $this->call('GET', 'http://'.self::HOST.'/api/plugins', [], [], [], [
            'HTTP_ORIGIN' => 'http://evil.example',
        ]);

        $this->assertFalse($simple->headers->has('Access-Control-Allow-Origin'));
    }
}

class ProbeAgentToken
{
    public function handle(Request $request, Closure $next): mixed
    {
        return $next($request);
    }
}
