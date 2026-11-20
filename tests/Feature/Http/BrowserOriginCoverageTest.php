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

    // Non-browser routes are gated by the caller's token middleware, recognised by a non-framework class name ending in `Token`.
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

    public function test_every_registered_api_route_has_origin_guard_except_token_routes(): void
    {
        $audit = $this->auditApiRoutes();

        $this->assertGreaterThan(0, $audit['checked']);
        $this->assertSame([], $audit['missing'], 'api/* routes without `browser.origin`: add it to the prefix group, '
            .'or, if called by a daemon/agent, protect with token middleware (class ending in `Token`).');
    }

    public function test_exemption_only_for_non_framework_token_middleware(): void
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

    public function test_cross_site_form_to_core_route_is_rejected_before_handler(): void
    {
        $this->call('POST', 'http://'.self::HOST.'/api/onboarding/complete', ['displayName' => 'Penyerang'], [], [], [
            'HTTP_ORIGIN' => 'http://evil.example',
            'CONTENT_TYPE' => 'application/x-www-form-urlencoded',
        ])->assertForbidden();

        $this->assertNull(Setting::where('key', 'onboarding_completed')->value('value'));
    }

    public function test_cross_site_read_of_core_route_is_rejected(): void
    {
        $this->call('GET', 'http://'.self::HOST.'/api/p2p/contacts', [], [], [], [
            'HTTP_ORIGIN' => 'http://evil.example',
        ])->assertForbidden();
    }

    public function test_same_origin_fetch_over_non_localhost_http_passes(): void
    {
        $this->call('PUT', 'http://'.self::HOST.'/api/dock-order', [], [], [], [
            'HTTP_ORIGIN' => 'http://'.self::HOST,
            'CONTENT_TYPE' => 'application/json',
        ], json_encode(['order' => []]))->assertSuccessful();
    }

    public function test_cors_opens_no_origin_for_api(): void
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
