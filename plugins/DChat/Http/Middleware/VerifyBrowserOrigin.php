<?php

namespace App\Plugins\DChat\Http\Middleware;

use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/**
 * Tutup vektor lintas-situs untuk seluruh prefix `api/plugins/dchat`.
 *
 * Route plugin di-load lewat loadRoutesFrom() DI LUAR grup `web`, jadi tidak pernah
 * kena middleware CSRF Laravel. Endpoint di sini mengadopsi node dan MENGIRIM PAKET
 * ke mesin lain — halaman mana pun yang kebetulan dibuka user tak boleh bisa
 * menyetirnya.
 *
 * Penjaganya sesempit mungkin: TOLAK hanya kalau `Sec-Fetch-Site` ADA dan bukan
 * `same-origin`/`none`. Browser selalu mengirimnya (fetch dari /workspace →
 * `same-origin`, dari situs lain → `cross-site`), klien non-browser (curl, suite
 * test) tidak mengirimnya sama sekali dan dibiarkan lewat. Salinan sadar dari pola
 * App\Plugins\DCode\Http\Middleware\VerifyBrowserOrigin — plugin sengaja tidak
 * saling meng-import supaya tetap bisa di-pack/uninstall sendiri-sendiri.
 */
class VerifyBrowserOrigin
{
    /** Nilai Sec-Fetch-Site yang sah: request dari halaman kita sendiri, atau bukan dari halaman. */
    private const ALLOWED = ['same-origin', 'none'];

    public function handle(Request $request, Closure $next): Response
    {
        $site = strtolower(trim((string) $request->headers->get('Sec-Fetch-Site', '')));

        if ($site !== '' && ! in_array($site, self::ALLOWED, true)) {
            return response()->json([
                'message' => 'Permintaan lintas-situs ditolak.',
            ], 403);
        }

        return $next($request);
    }
}
