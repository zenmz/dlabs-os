<?php

use App\Http\Middleware\RequireLicense;
use App\Http\Middleware\SetLocale;
use App\Http\Middleware\VerifyBrowserOrigin;
use App\Http\Middleware\VerifyMcpToken;
use Illuminate\Foundation\Application;
use Illuminate\Foundation\Configuration\Exceptions;
use Illuminate\Foundation\Configuration\Middleware;
use Illuminate\Http\Request;

return Application::configure(basePath: dirname(__DIR__))
    ->withRouting(
        web: __DIR__.'/../routes/web.php',
        commands: __DIR__.'/../routes/console.php',
        channels: __DIR__.'/../routes/channels.php',
        health: '/up',
    )
    ->withMiddleware(function (Middleware $middleware): void {
        // Global, BUKAN grup `web` — route plugin/widget dimuat lewat `loadRoutesFrom`
        // di provider masing-masing, di luar grup `web`, jadi middleware grup itu
        // tak menjangkaunya. app()->getLocale() harus benar di mana pun (MCP tool,
        // route paket, bukan cuma shell desktop).
        $middleware->append(SetLocale::class);

        // Route ai-chat, dock-order, desktop-icons & desktop-preferences dipanggil via fetch dari
        // Svelte (bukan form Blade), sama seperti route plugin lain yang juga di
        // luar proteksi CSRF — app ini single-user/localhost, bukan multi-tenant.
        $middleware->validateCsrfTokens(except: [
            'api/ai-chat/*',
            'api/dock-order',
            'api/desktop-icons',
            'api/widget-layout',
            'api/window-layout',
            'api/sidebar-widths',
            'api/desktop-preferences/*',
            'api/unsplash/track-download',
            'api/lock/*',
            'api/onboarding/*',
            'api/greeting/*',
            'api/p2p/*',
            'api/tasks*',
            'api/workspace/workflows*',
            // POST /api/licenses/decision/{id}/require — gerbang lisensi yang
            // dipanggil kernel lewat fetch saat mount window. Route plugin lain
            // memang di luar grup `web` (jadi tak pernah kena CSRF); yang ini
            // ada di routes/desktop.php, jadi harus disebut eksplisit.
            //
            // Sesempit mungkin, BUKAN `api/licenses/*`: pola lebar itu otomatis
            // ikut membebaskan endpoint POST licensing apa pun yang ditambahkan
            // nanti — pembebasan yang tak pernah diputuskan siapa-siapa.
            // Endpoint ini sendiri menuntut header `X-Requested-With`
            // (LicensingController::requireDecision), jadi situs lain tak bisa
            // memicunya lewat form/fetch sederhana tanpa kena preflight.
            'api/licenses/decision/*/require',
        ]);

        // Isi file yang disimpan editor DCode itu BYTE, bukan teks yang perlu dirapikan.
        // TrimStrings global memakan newline terakhirnya (tiap save = diff palsu
        // "\ No newline at end of file"), dan ConvertEmptyStringsToNull mengubah file yang
        // sengaja dikosongkan jadi null sehingga save-nya ditolak validasi. Dikecualikan
        // se-sempit mungkin: satu rute, bukan berdasarkan nama field `content` yang juga
        // dipakai plugin lain untuk teks biasa.
        $bukanIsiFile = fn (Request $request) => $request->is('api/plugins/dcode/file');
        $middleware->trimStrings(except: [$bukanIsiFile]);
        $middleware->convertEmptyStringsToNull(except: [$bukanIsiFile]);

        // Alias middleware proteksi endpoint MCP (routes/ai.php).
        $middleware->alias([
            'mcp.token' => VerifyMcpToken::class,
            'license' => RequireLicense::class,
            'browser.origin' => VerifyBrowserOrigin::class,
        ]);
    })
    ->withExceptions(function (Exceptions $exceptions): void {
        //
    })->create();
