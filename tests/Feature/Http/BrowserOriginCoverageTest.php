<?php

namespace Tests\Feature\Http;

use App\Models\Setting;
use App\Support\ProtectedPackage;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Routing\Route as RouteDefinition;
use Illuminate\Support\Facades\Route;
use ReflectionClass;
use Tests\TestCase;

class BrowserOriginCoverageTest extends TestCase
{
    use RefreshDatabase;

    private const HOST = 'server.test:5758';

    private function ownedByCoreOrBuiltIn(RouteDefinition $route): bool
    {
        $controller = $route->getControllerClass();

        if ($controller === null || ! class_exists($controller)) {
            return false;
        }

        $file = (string) (new ReflectionClass($controller))->getFileName();

        foreach (['plugins', 'widgets'] as $kind) {
            $root = base_path($kind).DIRECTORY_SEPARATOR;

            if (str_starts_with($file, $root)) {
                $folder = strtok(substr($file, strlen($root)), '/\\');

                return ProtectedPackage::fromManifestPath($root.$folder.'/manifest.json');
            }
        }

        return str_starts_with($file, app_path().DIRECTORY_SEPARATOR);
    }

    public function test_setiap_rute_api_inti_dan_paket_bawaan_memasang_penjaga_asal(): void
    {
        $missing = [];
        $checked = 0;

        foreach (Route::getRoutes() as $route) {
            if (! str_starts_with($route->uri(), 'api/') || ! $this->ownedByCoreOrBuiltIn($route)) {
                continue;
            }

            $checked++;

            if (! in_array('browser.origin', $route->gatherMiddleware(), true)) {
                $missing[] = implode('|', $route->methods()).' '.$route->uri();
            }
        }

        $this->assertGreaterThan(0, $checked);
        $this->assertSame([], $missing, 'Rute browser tanpa `browser.origin` (ADR-125): pasang di grup prefix-nya.');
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
