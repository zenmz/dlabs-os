<?php

namespace App\Http\Middleware;

use App\Licensing\Runtime\LicenseService;
use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/**
 * Gerbang route premium berdasar entitlement lokal (`LicenseService`).
 * Fail-closed: apa pun status selain `active` (absent/expired/revoked/
 * quarantined) ditolak 403. Dipakai `->middleware('license:{product_id}')`
 * di route file plugin masing-masing — BELUM dipasang di route produksi
 * mana pun (menunggu katalog produk berbayar nyata, Fase 6/7).
 */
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
