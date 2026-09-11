<?php

use App\Plugins\DMarketReleasePublishing\Http\Controllers\DMarketReleasePublishingController;
use Illuminate\Support\Facades\Route;

// Semua parameter di bawah SENGAJA string manual (bukan route-model-binding) —
// controller query sendiri, jadi tak butuh middleware SubstituteBindings
// (provider plugin di-load di luar grup `web`, lihat catatan di CLAUDE.md).
Route::prefix('api/plugins/dmarket-release-publishing')->name('api.plugins.dmarket-release-publishing.')->group(function () {
    Route::get('status', [DMarketReleasePublishingController::class, 'status'])->name('status');
    Route::get('releases', [DMarketReleasePublishingController::class, 'index'])->name('releases.index');
    Route::post('releases', [DMarketReleasePublishingController::class, 'store'])->name('releases.store');
    Route::post('releases/{releaseId}/withdraw', [DMarketReleasePublishingController::class, 'withdraw'])->name('releases.withdraw');
    Route::post('keys', [DMarketReleasePublishingController::class, 'generateKey'])->name('keys.store');
    Route::post('certs', [DMarketReleasePublishingController::class, 'requestCert'])->name('certs.store');
});
