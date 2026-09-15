<?php

namespace Tests\Feature\Support;

use App\Support\AichatdTransport;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

/**
 * The Laravel->aichatd transport has two shapes: Unix socket (the POSIX default) and loopback TCP
 * (the only option on Windows, whose CPython has no AF_UNIX).
 *
 * What is guarded here is not that either works, but that CONFIG is what picks. When that choice
 * breaks the symptom is silence rather than an error: Http would dial http://localhost, which on
 * that machine may well be answered by some other server.
 */
class AichatdTransportTest extends TestCase
{
    public function test_configured_base_sends_over_tcp(): void
    {
        config(['services.aichatd.base' => 'http://127.0.0.1:3036']);
        Http::fake();

        AichatdTransport::client()->post('/v1/invalidate');

        Http::assertSent(function (Request $r) {
            $this->assertSame('http://127.0.0.1:3036/v1/invalidate', $r->url());
            $this->assertArrayNotHasKey('curl', $r->toPsrRequest()->getHeaders());

            return true;
        });
    }

    public function test_empty_base_falls_back_to_unix_socket(): void
    {
        config([
            'services.aichatd.base' => '',
            'services.aichatd.socket' => '/tmp/aichatd.sock',
        ]);
        Http::fake();

        AichatdTransport::client()->post('/v1/invalidate');

        // The host stays a dummy localhost: libcurl ignores it once CURLOPT_UNIX_SOCKET_PATH is
        // set, but a URL without a host is not a valid URL.
        Http::assertSent(fn (Request $r) => $r->url() === 'http://localhost/v1/invalidate');
    }

    public function test_trailing_slash_on_base_does_not_double_the_url(): void
    {
        config(['services.aichatd.base' => 'http://127.0.0.1:3036/']);

        $this->assertSame('http://127.0.0.1:3036', AichatdTransport::base());
    }
}
