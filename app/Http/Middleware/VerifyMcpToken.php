<?php

namespace App\Http\Middleware;

use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/** Bearer-token guard for /mcp/dlabs (AICHAT_MCP_TOKEN); skipped when no token is configured. */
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
