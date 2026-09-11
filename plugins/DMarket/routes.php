<?php

use App\Plugins\DMarket\Http\Controllers\DMarketBuyerController;
use App\Plugins\DMarket\Http\Controllers\DMarketPackageController;
use App\Plugins\DMarket\Http\Controllers\GoodsCatalogController;
use App\Plugins\DMarket\Http\Controllers\GoodsOrderController;
use App\Plugins\DMarket\Http\Controllers\GoodsReputationController;
use Illuminate\Support\Facades\Route;

// {orderId} SENGAJA string manual (bukan route-model-binding) — controller
// query sendiri via OrderRecord::where('order_id', ...), pola sama DMarketOps.
Route::prefix('api/plugins/dmarket')->name('api.plugins.dmarket.')->group(function () {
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

    // --- bagian BARANG (vertikal marketplace, M1–M4) ------------------------
    // Terpisah tegas dari rute lisensi di atas: objeknya self-signed tanpa rantai
    // cert, ujungnya serah-terima, bukan entitlement.
    Route::prefix('goods')->name('goods.')->group(function () {
        Route::get('listings', [GoodsCatalogController::class, 'listings'])->name('listings.index');
        Route::post('listings', [GoodsCatalogController::class, 'publish'])->name('listings.publish');
        Route::post('listings/{listingId}/retire', [GoodsCatalogController::class, 'retire'])->name('listings.retire');
        Route::post('follow', [GoodsCatalogController::class, 'follow'])->name('follow');
        Route::delete('follow/{endpointId}', [GoodsCatalogController::class, 'unfollow'])->name('unfollow');
        Route::post('search', [GoodsCatalogController::class, 'search'])->name('search');
        Route::get('search/{queryId}', [GoodsCatalogController::class, 'searchResults'])->name('search.results');

        Route::get('orders', [GoodsOrderController::class, 'index'])->name('orders.index');
        Route::get('orders/{orderId}', [GoodsOrderController::class, 'show'])->name('orders.show');
        Route::post('orders', [GoodsOrderController::class, 'submit'])->name('orders.submit');
        Route::post('orders/{orderId}/contact', [GoodsOrderController::class, 'contact'])->name('orders.contact');
        Route::post('orders/{orderId}/report-payment', [GoodsOrderController::class, 'reportPayment'])->name('orders.report-payment');
        Route::post('orders/{orderId}/accept', [GoodsOrderController::class, 'accept'])->name('orders.accept');
        Route::post('orders/{orderId}/ship', [GoodsOrderController::class, 'ship'])->name('orders.ship');
        Route::post('orders/{orderId}/received', [GoodsOrderController::class, 'received'])->name('orders.received');
        Route::post('orders/{orderId}/dispute', [GoodsOrderController::class, 'dispute'])->name('orders.dispute');

        Route::get('receipts', [GoodsReputationController::class, 'index'])->name('receipts.index');
        Route::post('receipts', [GoodsReputationController::class, 'issue'])->name('receipts.issue');
        Route::post('receipts/{receiptId}/countersign', [GoodsReputationController::class, 'countersign'])->name('receipts.countersign');
        Route::get('reputation/{endpointId}', [GoodsReputationController::class, 'score'])->name('reputation');
    });
});
