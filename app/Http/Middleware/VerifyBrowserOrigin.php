<?php

namespace App\Http\Middleware;

use App\Support\ApiMessage;
use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

class VerifyBrowserOrigin
{
    private const TRUSTED_FETCH_SITES = ['same-origin', 'none'];

    private const SAFE_METHODS = ['GET', 'HEAD', 'OPTIONS'];

    private const DEFAULT_PORTS = ['http' => 80, 'https' => 443];

    public function handle(Request $request, Closure $next): Response
    {
        $site = strtolower(trim((string) $request->headers->get('Sec-Fetch-Site', '')));

        if ($site !== '') {
            return in_array($site, self::TRUSTED_FETCH_SITES, true)
                ? $next($request)
                : $this->reject('http.cross_site_rejected');
        }

        // Browser tak mengirim Sec-Fetch-* ke origin HTTP non-trustworthy (mis. http://server.test), jadi Origin jadi saksi berikutnya.
        $origin = $request->headers->get('Origin');
        $mutating = $this->isMutating($request);

        if ($origin !== null) {
            $origin = trim($origin);

            if (strtolower($origin) === 'null') {
                return $mutating ? $this->reject('http.cross_site_rejected') : $next($request);
            }

            return $this->sameOrigin($origin, $request)
                ? $next($request)
                : $this->reject('http.cross_site_rejected');
        }

        if ($mutating && ! $this->hasPreflightOnlyMarker($request)) {
            return $this->reject('http.request_marker_required');
        }

        return $next($request);
    }

    private function isMutating(Request $request): bool
    {
        return ! in_array(strtoupper($request->getRealMethod()), self::SAFE_METHODS, true)
            || ! in_array(strtoupper($request->getMethod()), self::SAFE_METHODS, true);
    }

    // Jalur klien tanpa Origin/Sec-Fetch-Site (curl, skrip lokal); browser lintas situs sudah disaring Origin di atas, jadi ini bukan pemaksa preflight.
    private function hasPreflightOnlyMarker(Request $request): bool
    {
        if ($request->headers->has('X-Requested-With') || $request->headers->has('X-DLabsOS-Request')) {
            return true;
        }

        $essence = strtolower(trim(explode(';', (string) $request->headers->get('Content-Type', ''), 2)[0]));

        return $essence === 'application/json' || (str_starts_with($essence, 'application/') && str_ends_with($essence, '+json'));
    }

    private function sameOrigin(string $origin, Request $request): bool
    {
        $claimed = $this->originTuple($origin);
        $host = (string) $request->headers->get('Host', '');

        if ($claimed === null || $host === '' || preg_match('#[/\\\\@?\#\s]#', $host)) {
            return false;
        }

        return $claimed === $this->originTuple($request->getScheme().'://'.$host);
    }

    /** @return array{0: string, 1: string, 2: int}|null */
    private function originTuple(string $origin): ?array
    {
        $parts = parse_url($origin);

        if (! is_array($parts) || ! isset($parts['scheme'], $parts['host'])) {
            return null;
        }

        if (isset($parts['user']) || isset($parts['pass']) || isset($parts['query']) || isset($parts['fragment'])
            || (isset($parts['path']) && $parts['path'] !== '')) {
            return null;
        }

        $scheme = strtolower($parts['scheme']);
        $port = $parts['port'] ?? self::DEFAULT_PORTS[$scheme] ?? null;

        if ($port === null) {
            return null;
        }

        return [$scheme, strtolower(rtrim($parts['host'], '.')), (int) $port];
    }

    private function reject(string $key): Response
    {
        return ApiMessage::error($key, [], 403);
    }
}
