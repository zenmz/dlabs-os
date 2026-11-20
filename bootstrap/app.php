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
        // Global, not the `web` group: package routes load via `loadRoutesFrom` outside that group.
        $middleware->append(SetLocale::class);

        // These routes are called via fetch from Svelte; like other plugin routes they sit outside CSRF (single-user, localhost).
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
            'api/agent-mesh/*',
            'api/tasks*',
            'api/workspace/workflows*',
            // Kept narrow, not `api/licenses/*`, so future licensing POST endpoints are not exempted by accident.
            // The endpoint requires `X-Requested-With` (LicensingController::requireDecision), forcing a preflight.
            'api/licenses/decision/*/require',
        ]);

        // DCode file content is bytes: TrimStrings eats the final newline and ConvertEmptyStringsToNull nulls an intentionally empty file.
        $notFileContent = fn (Request $request) => $request->is('api/plugins/dcode/file');
        $middleware->trimStrings(except: [$notFileContent]);
        $middleware->convertEmptyStringsToNull(except: [$notFileContent]);

        $middleware->alias([
            'mcp.token' => VerifyMcpToken::class,
            'license' => RequireLicense::class,
            'browser.origin' => VerifyBrowserOrigin::class,
        ]);
    })
    ->withExceptions(function (Exceptions $exceptions): void {
        //
    })->create();
