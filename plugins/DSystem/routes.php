<?php

use App\Plugins\DSystem\Http\Controllers\DSystemController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/plugins/dsystem')->name('api.plugins.dsystem.')->middleware('browser.origin')->group(function () {
    Route::get('/items', [DSystemController::class, 'items'])->name('items');
    Route::post('/install', [DSystemController::class, 'install'])->name('install');
    Route::post('/uninstall', [DSystemController::class, 'uninstall'])->name('uninstall');
    Route::get('/rebuild/status', [DSystemController::class, 'rebuildStatus'])->name('rebuild.status');
    Route::get('/updates', [DSystemController::class, 'updates'])->name('updates.index');
    Route::put('/updates/settings', [DSystemController::class, 'updatesSettings'])->name('updates.settings');
    Route::post('/updates/apply', [DSystemController::class, 'updatesApply'])->name('updates.apply');
    // repo names contain a colon (`plugin:DProject`), so the pattern is looser than the default
    Route::post('/updates/{name}/check', [DSystemController::class, 'updatesRepo'])
        ->where('name', '[A-Za-z0-9:._-]+')->name('updates.check');
    Route::get('/updates/{name}', [DSystemController::class, 'updatesRepo'])
        ->where('name', '[A-Za-z0-9:._-]+')->name('updates.repo');
    Route::get('/mcp', [DSystemController::class, 'mcpTools'])->name('mcp.show');
    Route::put('/mcp', [DSystemController::class, 'mcpUpdate'])->name('mcp.update');
});
