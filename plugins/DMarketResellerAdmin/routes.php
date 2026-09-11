<?php

use App\Plugins\DMarketResellerAdmin\Http\Controllers\DMarketResellerAdminController;
use Illuminate\Support\Facades\Route;

// {certId} SENGAJA string manual (bukan route-model-binding) — cert bukan baris
// Eloquent, ia direkonstruksi dari governance forest. Provider plugin di-load di
// luar grup `web`, jadi tak ada SubstituteBindings (lihat catatan di CLAUDE.md).
Route::prefix('api/plugins/dmarket-reseller-admin')->name('api.plugins.dmarket-reseller-admin.')->group(function () {
    Route::get('resellers', [DMarketResellerAdminController::class, 'index'])->name('resellers.index');
    Route::post('resellers/{certId}/topup', [DMarketResellerAdminController::class, 'topup'])->name('resellers.topup');
    Route::post('resellers/{certId}/cascade-revoke', [DMarketResellerAdminController::class, 'cascadeRevoke'])->name('resellers.cascade-revoke');
});
