<?php

use App\Plugins\DMarketReseller\Http\Controllers\DMarketResellerController;
use Illuminate\Support\Facades\Route;

// {orderId}/{licenseId} SENGAJA string manual (bukan route-model-binding) —
// controller query sendiri; provider plugin di-load di luar grup `web` jadi tak
// ada SubstituteBindings (lihat catatan di CLAUDE.md).
Route::prefix('api/plugins/dmarket-reseller')->name('api.plugins.dmarket-reseller.')->group(function () {
    Route::get('status', [DMarketResellerController::class, 'status'])->name('status');
    Route::post('keys', [DMarketResellerController::class, 'generateKey'])->name('keys.store');
    Route::post('certs', [DMarketResellerController::class, 'requestCert'])->name('certs.store');

    Route::get('offers', [DMarketResellerController::class, 'offers'])->name('offers.index');
    Route::post('offers', [DMarketResellerController::class, 'storeOffer'])->name('offers.store');

    Route::get('orders', [DMarketResellerController::class, 'orders'])->name('orders.index');
    Route::post('orders/{orderId}/accept', [DMarketResellerController::class, 'acceptOrder'])->name('orders.accept');
    Route::post('orders/{orderId}/reject', [DMarketResellerController::class, 'rejectOrder'])->name('orders.reject');
    Route::post('orders/{orderId}/expire', [DMarketResellerController::class, 'expireOrder'])->name('orders.expire');
    Route::post('orders/{orderId}/approve', [DMarketResellerController::class, 'approveOrder'])->name('orders.approve');

    Route::get('licenses', [DMarketResellerController::class, 'licenses'])->name('licenses.index');
    Route::post('licenses/{licenseId}/renew', [DMarketResellerController::class, 'renewLicense'])->name('licenses.renew');
    Route::post('licenses/{licenseId}/revoke', [DMarketResellerController::class, 'revokeLicense'])->name('licenses.revoke');
    Route::post('licenses/{licenseId}/migrate', [DMarketResellerController::class, 'migrateLicense'])->name('licenses.migrate');
});
