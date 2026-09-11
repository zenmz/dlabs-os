<?php

use App\Plugins\DMarketOps\Http\Controllers\DMarketOpsController;
use Illuminate\Support\Facades\Route;

// {requestId} di bawah SENGAJA string manual (bukan route-model-binding) —
// controller query sendiri via SigningRequest::where('request_id', ...), jadi
// tak butuh middleware SubstituteBindings (provider plugin di-load di luar
// grup `web`, lihat catatan di CLAUDE.md).
Route::prefix('api/plugins/dmarket-ops')->name('api.plugins.dmarket-ops.')->group(function () {
    Route::get('status', [DMarketOpsController::class, 'status'])->name('status');
    Route::get('requests', [DMarketOpsController::class, 'index'])->name('requests.index');
    Route::post('requests', [DMarketOpsController::class, 'store'])->name('requests.store');
    Route::post('requests/{requestId}/issue', [DMarketOpsController::class, 'issue'])->name('requests.issue');
    Route::delete('requests/{requestId}', [DMarketOpsController::class, 'destroy'])->name('requests.destroy');
});
