<?php

namespace App\AgentMesh\Answering;

use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/** Bearer guard for /mcp/agent: the token must be a live scoped token; it binds the call scope for the tools. */
class VerifyAgentScope
{
    public function __construct(private ScopedTokens $tokens) {}

    public function handle(Request $request, Closure $next): Response
    {
        $call = $this->tokens->resolve((string) $request->bearerToken());
        if ($call === null) {
            return response()->json(['error' => 'Unauthorized'], 401);
        }
        app()->instance(ScopedCall::class, $call);

        return $next($request);
    }
}
