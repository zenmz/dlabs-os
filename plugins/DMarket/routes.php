<?php

use App\Plugins\DMarket\Http\Controllers\DMarketBuyerController;
use App\Plugins\DMarket\Http\Controllers\DMarketPackageController;
use Illuminate\Support\Facades\Route;

// {orderId} SENGAJA string manual (bukan route-model-binding) — controller
// query sendiri via OrderRecord::where('order_id', ...), pola sama DMarketOps.
Route::prefix('api/plugins/dmarket')->name('api.plugins.dmarket.')->middleware('browser.origin')->group(function () {
    Route::get('catalog', [DMarketBuyerController::class, 'catalog'])->name('catalog');
    Route::get('orders', [DMarketBuyerController::class, 'orders'])->name('orders.index');
    Route::post('orders', [DMarketBuyerController::class, 'storeOrder'])->name('orders.store');
    Route::post('orders/{orderId}/report-payment', [DMarketBuyerController::class, 'reportPayment'])->name('orders.report-payment');
    Route::post('orders/{orderId}/cancel', [DMarketBuyerController::class, 'cancel'])->name('orders.cancel');
    Route::get('licenses', [DMarketBuyerController::class, 'licenses'])->name('licenses.index');

    // --- PAKET & INSTALASI (byte artifact) ----------------------------------
    // Lisensi memberi HAK PAKAI; bagian ini soal BYTE-nya: menarik, memverifikasi,
    // memasang. Dipisah dari rute lisensi karena keduanya bisa berbeda keadaan —
    // lisensi aktif sementara byte-nya belum sampai adalah hal yang normal.
    // `rebuild` didaftarkan SEBELUM `{releaseId}` supaya tak tertelan wildcard.
    Route::prefix('packages')->name('packages.')->group(function () {
        Route::get('/', [DMarketPackageController::class, 'index'])->name('index');
        Route::get('rebuild', [DMarketPackageController::class, 'rebuildStatus'])->name('rebuild');
        Route::get('{releaseId}', [DMarketPackageController::class, 'show'])->name('show');
        Route::post('{releaseId}/fetch', [DMarketPackageController::class, 'fetch'])->name('fetch');
        Route::post('{releaseId}/install', [DMarketPackageController::class, 'install'])->name('install');
    });
});
