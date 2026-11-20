<?php

namespace App\Http\Middleware;

use App\Licensing\Runtime\LicenseService;
use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/** Fail-closed license gate: any status other than `active` gets 403. Used as `license:{product_id}`. */
class RequireLicense
{
    public function __construct(private readonly LicenseService $license) {}

    public function handle(Request $request, Closure $next, string $productId): Response
    {
        $decision = $this->license->require($productId);

        if (! $decision->allowed) {
            return response()->json([
                'error' => 'license_required',
                ...$decision->toArray(),
            ], 403);
        }

        return $next($request);
    }
}
