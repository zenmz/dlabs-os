<?php

use App\Http\Controllers\Workspace\ActivityController;
use App\Http\Controllers\Workspace\DesktopController;
use App\Http\Controllers\Workspace\DesktopIconsController;
use App\Http\Controllers\Workspace\DesktopPreferencesController;
use App\Http\Controllers\Workspace\DockOrderController;
use App\Http\Controllers\Workspace\LicensingController;
use App\Http\Controllers\Workspace\LockController;
use App\Http\Controllers\Workspace\OnboardingController;
use App\Http\Controllers\Workspace\P2pController;
use App\Http\Controllers\Workspace\P2pPairingController;
use App\Http\Controllers\Workspace\PluginController;
use App\Http\Controllers\Workspace\SidebarWidthController;
use App\Http\Controllers\Workspace\SystemHealthController;
use App\Http\Controllers\Workspace\TaskController;
use App\Http\Controllers\Workspace\ThemeController;
use App\Http\Controllers\Workspace\UnsplashController;
use App\Http\Controllers\Workspace\WidgetLayoutController;
use App\Http\Controllers\Workspace\WindowLayoutController;
use App\Http\Controllers\Workspace\WorkflowArtifactController;
use App\Http\Controllers\Workspace\WorkflowController;
use Illuminate\Support\Facades\Route;

// Desktop shell (DesktopController) and its fetch APIs; plugin/widget routes load per package via {Name}ServiceProvider.

Route::get('/', [DesktopController::class, 'index'])->name('workspace');

Route::redirect('/workspace', '/', 301);

Route::prefix('api')->name('api.')->middleware('browser.origin')->group(function () {
    Route::get('/plugins', [PluginController::class, 'index'])->name('plugins.index');

    Route::get('/dock-order', [DockOrderController::class, 'show'])->name('dock-order.show');
    Route::put('/dock-order', [DockOrderController::class, 'update'])->name('dock-order.update');

    // Desktop app shortcuts, owned by the shell (DesktopIconsController).
    Route::get('/desktop-icons', [DesktopIconsController::class, 'show'])->name('desktop-icons.show');
    Route::put('/desktop-icons', [DesktopIconsController::class, 'update'])->name('desktop-icons.update');

    // Widget grid positions, a cross-widget core concern (WidgetLayoutController).
    Route::get('/widget-layout', [WidgetLayoutController::class, 'show'])->name('widget-layout.show');
    Route::put('/widget-layout', [WidgetLayoutController::class, 'update'])->name('widget-layout.update');

    // Desktop window positions/sizes, stored server-side so get_desktop_context can read them anytime (WindowLayoutController).
    Route::get('/window-layout', [WindowLayoutController::class, 'show'])->name('window-layout.show');
    Route::put('/window-layout', [WindowLayoutController::class, 'update'])->name('window-layout.update');

    // <Sidebar> width keyed by plugin slug, a core concern (SidebarWidthController).
    Route::get('/sidebar-widths', [SidebarWidthController::class, 'show'])->name('sidebar-widths.show');
    Route::put('/sidebar-widths', [SidebarWidthController::class, 'update'])->name('sidebar-widths.update');

    Route::prefix('desktop-preferences')->name('desktop-preferences.')->group(function () {
        Route::get('/background', [DesktopPreferencesController::class, 'showBackground'])->name('background.show');
        Route::put('/background', [DesktopPreferencesController::class, 'updateBackground'])->name('background.update');
        Route::get('/theme', [DesktopPreferencesController::class, 'showTheme'])->name('theme.show');
        Route::put('/theme', [DesktopPreferencesController::class, 'updateTheme'])->name('theme.update');
        // Skin = custom theme, a separate axis from theme (light/dark mode).
        Route::get('/skin', [DesktopPreferencesController::class, 'showSkin'])->name('skin.show');
        Route::put('/skin', [DesktopPreferencesController::class, 'updateSkin'])->name('skin.update');
        Route::get('/locale', [DesktopPreferencesController::class, 'showLocale'])->name('locale.show');
        Route::put('/locale', [DesktopPreferencesController::class, 'updateLocale'])->name('locale.update');
    });

    // Installed skins plus raw CSS served for the <link> injected by skinStore.js.
    Route::get('/themes', [ThemeController::class, 'index'])->name('themes.index');
    Route::get('/themes/{slug}/css', [ThemeController::class, 'css'])->name('themes.css');

    Route::post('/onboarding/complete', [OnboardingController::class, 'complete'])->name('onboarding.complete');

    // Screen lock (PIN); `verify` is throttled against brute force.
    Route::prefix('lock')->name('lock.')->group(function () {
        Route::get('/status', [LockController::class, 'status'])->name('status');
        Route::put('/pin', [LockController::class, 'setPin'])->name('pin.set');
        Route::delete('/pin', [LockController::class, 'disablePin'])->name('pin.disable');
        Route::put('/idle', [LockController::class, 'updateIdle'])->name('idle');
        Route::post('/verify', [LockController::class, 'verify'])->middleware('throttle:8,1')->name('verify');
        // Called by lockStore.js on `locked` change; server-side "away" signal (P2pService::isAway()).
        Route::post('/presence', [LockController::class, 'updatePresence'])->name('presence');
    });

    Route::prefix('unsplash')->name('unsplash.')->group(function () {
        Route::get('/search', [UnsplashController::class, 'search'])->name('search');
        Route::post('/track-download', [UnsplashController::class, 'trackDownload'])->name('track-download');
    });

    // Kernel P2P core: realtime messaging goes browser-to-daemon (SSE); here only daemon+ICE info, contacts, relay config and interim message history.
    Route::prefix('p2p')->name('p2p.')->group(function () {
        Route::get('/info', [P2pController::class, 'info'])->name('info');
        Route::get('/contacts', [P2pController::class, 'contacts'])->name('contacts.index');
        Route::get('/contacts/search', [P2pController::class, 'searchContacts'])->name('contacts.search');
        Route::post('/contacts', [P2pController::class, 'addContact'])->name('contacts.store');
        Route::put('/contacts/{endpoint_id}/local-name', [P2pController::class, 'setLocalName'])->name('contacts.local-name');
        Route::delete('/contacts/{endpoint_id}', [P2pController::class, 'removeContact'])->name('contacts.destroy');
        Route::get('/pins', [P2pController::class, 'pins'])->name('pins.index');
        Route::put('/pins/{endpoint_id}', [P2pController::class, 'setPin'])->name('pins.set');
        Route::post('/trust/qr-nonce', [P2pController::class, 'issueTrustQrNonce'])->name('trust.qr-nonce');
        Route::get('/config', [P2pController::class, 'config'])->name('config.show');
        Route::put('/config', [P2pController::class, 'updateConfig'])->name('config.update');
        Route::get('/delegate-config', [P2pController::class, 'delegateConfig'])->name('delegate-config.show');
        Route::put('/delegate-config', [P2pController::class, 'updateDelegateConfig'])->name('delegate-config.update');
        Route::get('/ca/status', [P2pController::class, 'caStatus'])->name('ca.status');
        Route::post('/ca/issue', [P2pController::class, 'caIssue'])->name('ca.issue');
        Route::post('/ca/import-cert', [P2pController::class, 'caImportCert'])->name('ca.import-cert');
        Route::get('/ca/trust', [P2pController::class, 'caTrustList'])->name('ca.trust.index');
        Route::post('/ca/trust', [P2pController::class, 'caTrustAdd'])->name('ca.trust.store');
        Route::delete('/ca/trust/{ca_pubkey}', [P2pController::class, 'caTrustRemove'])->name('ca.trust.destroy');
        Route::get('/agent-profile', [P2pController::class, 'agentProfile'])->name('agent-profile.show');
        Route::put('/agent-profile', [P2pController::class, 'updateAgentProfile'])->name('agent-profile.update');
        Route::get('/peer-agents', [P2pController::class, 'peerAgents'])->name('peer-agents.index');
        Route::get('/mailbox/diagnostics', [P2pController::class, 'mailboxDiagnostics'])->name('mailbox.diagnostics');
        Route::post('/mailbox/compact', [P2pController::class, 'mailboxCompact'])->name('mailbox.compact');

        // Ephemeral live pairing and LAN discovery
        Route::prefix('pairing')->name('pairing.')->group(function () {
            Route::post('/create', [P2pPairingController::class, 'create'])->name('create');
            Route::get('/session/{token}', [P2pPairingController::class, 'show'])->name('session');
            Route::post('/join', [P2pPairingController::class, 'join'])->name('join');
            Route::post('/confirm', [P2pPairingController::class, 'confirm'])->name('confirm');
            Route::post('/cancel', [P2pPairingController::class, 'cancel'])->name('cancel');
            Route::get('/lan-neighbors', [P2pPairingController::class, 'lanNeighbors'])->name('lan-neighbors');
        });
    });

    // License Forest (app/Licensing/Store): read-only introspection/debug.
    Route::prefix('licenses')->name('licenses.')->group(function () {
        Route::get('/status', [LicensingController::class, 'status'])->name('status');
        Route::post('/snapshot', [LicensingController::class, 'snapshot'])->name('snapshot');
        Route::get('/entitlements/{product_id}', [LicensingController::class, 'entitlement'])->name('entitlements.show');
        Route::get('/decision/{product_id}', [LicensingController::class, 'decision'])->name('decision.show');
        Route::post('/decision/{product_id}/require', [LicensingController::class, 'requireDecision'])->name('decision.require');
        Route::get('/events', [LicensingController::class, 'events'])->name('events.index');
    });

    // Tasks and agenda
    Route::prefix('tasks')->name('tasks.')->group(function () {
        Route::get('/', [TaskController::class, 'index'])->name('index');
        Route::post('/', [TaskController::class, 'store'])->name('store');
        Route::get('/{task}', [TaskController::class, 'show'])->name('show');
        Route::put('/{task}', [TaskController::class, 'update'])->name('update');
        Route::post('/{task}/toggle', [TaskController::class, 'toggle'])->name('toggle');
        Route::post('/{task}/delegate', [TaskController::class, 'delegate'])->name('delegate');
        Route::post('/sync-remote', [TaskController::class, 'syncRemote'])->name('sync-remote');
        Route::delete('/{task}', [TaskController::class, 'destroy'])->name('destroy');
    });

    // Multi-agent workflows
    Route::prefix('workspace/workflows')->name('workspace.workflows.')->group(function () {
        Route::get('/', [WorkflowController::class, 'index'])->name('index');
        Route::post('/', [WorkflowController::class, 'store'])->name('store');
        Route::get('/{uuid}', [WorkflowController::class, 'show'])->name('show');
        Route::post('/{uuid}/advance', [WorkflowController::class, 'advance'])->name('advance');
        Route::post('/{uuid}/pause', [WorkflowController::class, 'pause'])->name('pause');
        Route::post('/{uuid}/resume', [WorkflowController::class, 'resume'])->name('resume');
        Route::get('/{uuid}/artifacts', [WorkflowArtifactController::class, 'index'])->name('artifacts.index');
        Route::post('/{uuid}/artifacts', [WorkflowArtifactController::class, 'store'])->name('artifacts.store');
    });

    // Artifacts direct access (download and preview)
    Route::prefix('workspace/artifacts')->name('workspace.artifacts.')->group(function () {
        Route::get('/{uuid}/download', [WorkflowArtifactController::class, 'download'])->name('download');
        Route::get('/{uuid}/preview', [WorkflowArtifactController::class, 'preview'])->name('preview');
    });

    // Activity timeline and audit trail
    Route::prefix('workspace/activities')->name('workspace.activities.')->group(function () {
        Route::get('/', [ActivityController::class, 'index'])->name('index');
        Route::get('/{uuid}', [ActivityController::class, 'show'])->name('show');
    });

    // System health and daemon monitoring
    Route::prefix('workspace/system')->name('workspace.system.')->group(function () {
        Route::get('/daemons', [SystemHealthController::class, 'daemons'])->name('daemons.index');
        Route::get('/daemons/{slug}', [SystemHealthController::class, 'daemon'])->name('daemons.show');
        Route::get('/daemons/{slug}/logs', [SystemHealthController::class, 'logs'])->name('daemons.logs');
        Route::post('/daemons/{slug}/action', [SystemHealthController::class, 'action'])->name('daemons.action');
        Route::get('/metrics', [SystemHealthController::class, 'metrics'])->name('metrics');
    });
});
