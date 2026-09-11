<?php

namespace App\Http\Middleware;

use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/**
 * Proteksi endpoint MCP (/mcp/dlabs). Single-user localhost → cukup satu bearer token bersama
 * (AICHAT_MCP_TOKEN) yang di-inject Laravel ke konfigurasi mcp_servers aichatd. Bukan
 * multi-tenant/OAuth — sekadar mencegah proses lokal lain menabrak endpoint tak sengaja.
 *
 * Kalau token tak diset di config (belum dikonfigurasi), lewati proteksi (dev/first-run).
 */
class VerifyMcpToken
{
    public function handle(Request $request, Closure $next): Response
    {
        $expected = (string) config('services.aichatd.mcp_token', '');

        if ($expected !== '') {
            $provided = (string) $request->bearerToken();
            if (! hash_equals($expected, $provided)) {
                return response()->json(['error' => 'Unauthorized'], 401);
            }
        }

        return $next($request);
    }
}
