<?php

use App\Plugins\DSystem\Http\Controllers\DSystemController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/plugins/dsystem')->name('api.plugins.dsystem.')->group(function () {
    Route::get('/items', [DSystemController::class, 'items'])->name('items');
    Route::post('/install', [DSystemController::class, 'install'])->name('install');
    Route::post('/uninstall', [DSystemController::class, 'uninstall'])->name('uninstall');
    Route::get('/rebuild/status', [DSystemController::class, 'rebuildStatus'])->name('rebuild.status');
    Route::get('/updates', [DSystemController::class, 'updates'])->name('updates.index');
    Route::post('/updates/check', [DSystemController::class, 'updatesCheck'])->name('updates.check');
    Route::post('/updates/apply', [DSystemController::class, 'updatesApply'])->name('updates.apply');
    Route::get('/mcp', [DSystemController::class, 'mcpTools'])->name('mcp.show');
    Route::put('/mcp', [DSystemController::class, 'mcpUpdate'])->name('mcp.update');
});
