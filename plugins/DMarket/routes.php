<?php

use App\Plugins\DMarket\Http\Controllers\DMarketBuyerController;
use App\Plugins\DMarket\Http\Controllers\DMarketPackageController;
use Illuminate\Support\Facades\Route;

// {orderId} is a manual string (no model binding): the controller queries OrderRecord::where('order_id', ...)
Route::prefix('api/plugins/dmarket')->name('api.plugins.dmarket.')->middleware('browser.origin')->group(function () {
    Route::get('catalog', [DMarketBuyerController::class, 'catalog'])->name('catalog');
    Route::get('orders', [DMarketBuyerController::class, 'orders'])->name('orders.index');
    Route::post('orders', [DMarketBuyerController::class, 'storeOrder'])->name('orders.store');
    Route::post('orders/{orderId}/report-payment', [DMarketBuyerController::class, 'reportPayment'])->name('orders.report-payment');
    Route::post('orders/{orderId}/cancel', [DMarketBuyerController::class, 'cancel'])->name('orders.cancel');
    Route::get('licenses', [DMarketBuyerController::class, 'licenses'])->name('licenses.index');

    // packages: bytes are separate from license routes (license can be active before bytes arrive); `rebuild` precedes `{releaseId}` to avoid the wildcard
    Route::prefix('packages')->name('packages.')->group(function () {
        Route::get('/', [DMarketPackageController::class, 'index'])->name('index');
        Route::get('rebuild', [DMarketPackageController::class, 'rebuildStatus'])->name('rebuild');
        Route::get('{releaseId}', [DMarketPackageController::class, 'show'])->name('show');
        Route::post('{releaseId}/fetch', [DMarketPackageController::class, 'fetch'])->name('fetch');
        Route::post('{releaseId}/install', [DMarketPackageController::class, 'install'])->name('install');
    });
});
