<?php

namespace App\Support;

use Illuminate\Http\Client\PendingRequest;
use Illuminate\Support\Facades\Http;

/**
 * The one place that decides HOW Laravel reaches aichatd.
 *
 * The Unix socket stays the POSIX default, unchanged. Windows has no such option — CPython
 * there does not expose AF_UNIX at all, so `uvicorn --uds` cannot bind — and uses loopback
 * TCP like metricsd and p2pd do.
 *
 * Config decides, not PHP_OS_FAMILY at three call sites: callers need not know the transport,
 * and a POSIX deployment that genuinely wants TCP only has to set AICHATD_BASE.
 */
final class AichatdTransport
{
    /** HTTP client already pointed at the right transport for this machine. */
    public static function client(): PendingRequest
    {
        if (self::base() !== '') {
            return Http::baseUrl(self::base());
        }

        // libcurl ignores the URL host when a socket is set, but one still has to be there.
        return Http::baseUrl('http://localhost')
            ->withOptions(['curl' => [CURLOPT_UNIX_SOCKET_PATH => config('services.aichatd.socket')]]);
    }

    /** TCP base when set; an empty string means the transport is the Unix socket. */
    public static function base(): string
    {
        return rtrim((string) config('services.aichatd.base', ''), '/');
    }
}
