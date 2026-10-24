<?php

namespace Tests\Feature\Http;

use App\Http\Middleware\VerifyBrowserOrigin;
use Illuminate\Support\Facades\Route;
use PHPUnit\Framework\Attributes\DataProvider;
use Tests\TestCase;

class VerifyBrowserOriginTest extends TestCase
{
    private const PATH = '/__test/browser-origin';

    private const HOST = 'server.test:5758';

    private int $handlerHits = 0;

    protected function setUp(): void
    {
        parent::setUp();

        $this->handlerHits = 0;

        Route::middleware(VerifyBrowserOrigin::class)->any(self::PATH, function () {
            $this->handlerHits++;

            return response()->json(['ok' => true, 'method' => request()->method()]);
        });

        Route::middleware('browser.origin')->post('/__test/browser-origin-alias', fn () => response()->json(['ok' => true]));
    }

    private function send(string $method, ?string $site, ?string $origin, ?string $contentType, bool $xrw, string $host = self::HOST, string $scheme = 'http', array $params = [], array $extra = [])
    {
        $server = $extra;
        if ($site !== null) {
            $server['HTTP_SEC_FETCH_SITE'] = $site;
        }
        if ($origin !== null) {
            $server['HTTP_ORIGIN'] = $origin;
        }
        if ($contentType !== null) {
            $server['CONTENT_TYPE'] = $contentType;
        }
        if ($xrw) {
            $server['HTTP_X_REQUESTED_WITH'] = 'XMLHttpRequest';
        }

        return $this->call($method, "{$scheme}://{$host}".self::PATH, $params, [], [], $server);
    }

    public static function matrix(): iterable
    {
        $sites = ['same-origin', 'none', 'same-site', 'cross-site', null];
        $origins = ['same' => 'http://'.self::HOST, 'other' => 'http://evil.example', 'null' => 'null', 'absent' => null];
        $methods = ['GET', 'POST', 'PUT', 'DELETE'];
        $types = ['json' => 'application/json', 'form' => 'application/x-www-form-urlencoded', 'multipart' => 'multipart/form-data; boundary=x', 'none' => null];

        foreach ($sites as $site) {
            foreach ($origins as $originLabel => $origin) {
                foreach ($methods as $method) {
                    foreach ($types as $typeLabel => $type) {
                        foreach ([false, true] as $xrw) {
                            $label = sprintf('%s|origin=%s|%s|%s|xrw=%s', $site ?? 'absent', $originLabel, $method, $typeLabel, $xrw ? 'y' : 'n');
                            yield $label => [$method, $site, $origin, $type, $xrw, self::expected($method, $site, $originLabel, $typeLabel, $xrw)];
                        }
                    }
                }
            }
        }
    }

    private static function expected(string $method, ?string $site, string $origin, string $type, bool $xrw): int
    {
        $mutating = $method !== 'GET';

        return match (true) {
            in_array($site, ['same-site', 'cross-site'], true) => 403,
            $site !== null => 200,
            $origin === 'same' => 200,
            $origin === 'other' => 403,
            $origin === 'null' => $mutating ? 403 : 200,
            ! $mutating => 200,
            $type === 'json' || $xrw => 200,
            default => 403,
        };
    }

    #[DataProvider('matrix')]
    public function test_matriks_header_metode_dan_content_type(string $method, ?string $site, ?string $origin, ?string $contentType, bool $xrw, int $status): void
    {
        $response = $this->send($method, $site, $origin, $contentType, $xrw);

        $response->assertStatus($status);
        $this->assertSame($status === 200 ? 1 : 0, $this->handlerHits);
    }

    public static function anyHost(): iterable
    {
        foreach (['server.test:5758', 'server.test', '127.0.0.1:8000', 'localhost:5758', '192.168.12.34:5758', 'acak-'.substr(md5((string) mt_rand()), 0, 6).'.lan:9000', '[::1]:5758'] as $host) {
            yield $host => [$host];
        }
    }

    #[DataProvider('anyHost')]
    public function test_host_apa_pun_yang_sama_dengan_origin_lolos(string $host): void
    {
        foreach (['POST', 'PUT', 'DELETE'] as $method) {
            $this->send($method, null, 'http://'.$host, 'application/x-www-form-urlencoded', false, $host)->assertOk();
            $this->send($method, null, 'http://'.$host, 'multipart/form-data; boundary=x', false, $host)->assertOk();
            $this->send($method, null, 'http://evil.example', 'application/json', true, $host)->assertForbidden();
        }
    }

    public function test_poc_form_post_dari_situs_lain_tanpa_fetch_metadata_ditolak(): void
    {
        $this->send('POST', null, 'http://evil.example', 'application/x-www-form-urlencoded', false, params: ['name' => 'x'])
            ->assertForbidden()
            ->assertJson(['key' => 'http.cross_site_rejected', 'message' => __('http.cross_site_rejected')]);

        $this->assertSame(0, $this->handlerHits);
    }

    public function test_spoofing_method_lewat_form_tak_sampai_handler(): void
    {
        $this->send('POST', null, 'http://evil.example', 'application/x-www-form-urlencoded', false, params: ['_method' => 'DELETE'])->assertForbidden();
        $this->send('POST', null, 'null', 'application/x-www-form-urlencoded', false, params: ['_method' => 'DELETE'])->assertForbidden();
        $this->send('POST', null, null, 'application/x-www-form-urlencoded', false, params: ['_method' => 'DELETE'])->assertForbidden();
        $this->send('POST', 'cross-site', 'http://evil.example', 'application/x-www-form-urlencoded', false, params: ['_method' => 'DELETE'])->assertForbidden();
        $this->send('POST', null, null, 'application/x-www-form-urlencoded', false, params: ['_method' => 'GET'])->assertForbidden();
        $this->assertSame(0, $this->handlerHits);

        $this->send('POST', null, 'http://'.self::HOST, 'application/x-www-form-urlencoded', false, params: ['_method' => 'DELETE'])
            ->assertOk()
            ->assertJson(['method' => 'DELETE']);
    }

    public function test_klien_lokal_tanpa_browser_lolos_dengan_penanda(): void
    {
        $this->send('POST', null, null, null, false, extra: ['HTTP_X_DLABSOS_REQUEST' => '1'])->assertOk();
        $this->send('DELETE', null, null, 'application/x-www-form-urlencoded', false, extra: ['HTTP_X_DLABSOS_REQUEST' => '1'])->assertOk();
        $this->send('POST', null, null, 'application/json; charset=utf-8', false)->assertOk();
        $this->send('POST', null, null, 'application/vnd.api+json', false)->assertOk();

        $this->send('POST', null, null, null, false)
            ->assertForbidden()
            ->assertJson(['key' => 'http.request_marker_required']);
    }

    public function test_content_type_sederhana_yang_menyamar_json_ditolak(): void
    {
        $this->send('POST', null, null, 'text/plain; x=/json', false)->assertForbidden();
        $this->send('POST', null, null, 'text/plain+json', false)->assertForbidden();
        $this->send('POST', null, null, 'multipart/form-data; boundary=application/json', false)->assertForbidden();
    }

    public function test_normalisasi_origin(): void
    {
        $this->send('POST', null, 'HTTP://Server.Test:5758', null, false)->assertOk();
        $this->send('POST', null, 'http://server.test', null, false, 'server.test:80')->assertOk();
        $this->send('POST', null, 'http://server.test:80', null, false, 'server.test')->assertOk();
        $this->send('POST', null, 'https://server.test', null, false, 'server.test:443', 'https')->assertOk();

        $this->send('POST', null, 'https://server.test:5758', null, false)->assertForbidden();
        $this->send('POST', null, 'http://server.test:5759', null, false)->assertForbidden();
        $this->send('POST', null, 'http://server.test.evil.example:5758', null, false)->assertForbidden();
        $this->send('POST', null, 'http://server.test:5758/path', null, false)->assertForbidden();
        $this->send('POST', null, 'http://user@server.test:5758', null, false)->assertForbidden();
        $this->send('POST', null, 'server.test:5758', null, false)->assertForbidden();
        $this->send('POST', null, 'ftp://server.test:5758', null, false)->assertForbidden();
        $this->send('POST', null, '', null, false)->assertForbidden();
    }

    public function test_sec_fetch_site_tak_peka_huruf_dan_nilai_asing_ditolak(): void
    {
        $this->send('POST', 'Cross-Site', 'http://'.self::HOST, 'application/json', true)->assertForbidden();
        $this->send('POST', ' SAME-SITE ', 'http://'.self::HOST, 'application/json', true)->assertForbidden();
        $this->send('POST', 'weird', 'http://'.self::HOST, 'application/json', true)->assertForbidden();
        $this->send('POST', 'Same-Origin', 'http://evil.example', null, false)->assertOk();
    }

    public function test_https_di_belakang_proxy_tls_lolos_lewat_fetch_metadata(): void
    {
        $this->send('POST', 'same-origin', 'https://server.test:15443', 'multipart/form-data; boundary=x', false, 'server.test:15443')->assertOk();
        $this->send('POST', null, 'https://server.test:15443', 'multipart/form-data; boundary=x', false, 'server.test:15443')->assertForbidden();
    }

    public function test_alias_middleware_terdaftar(): void
    {
        $this->call('POST', 'http://'.self::HOST.'/__test/browser-origin-alias', [], [], [], ['HTTP_ORIGIN' => 'http://evil.example'])->assertForbidden();
        $this->call('POST', 'http://'.self::HOST.'/__test/browser-origin-alias', [], [], [], ['HTTP_ORIGIN' => 'http://'.self::HOST])->assertOk();
    }
}
