<?php

use App\Plugins\DMarketCatalog\Http\Controllers\DMarketCatalogController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/plugins/dmarket-catalog')->name('api.plugins.dmarket-catalog.')->group(function () {
    Route::get('status', [DMarketCatalogController::class, 'status'])->name('status');
    Route::get('products', [DMarketCatalogController::class, 'index'])->name('products.index');
    Route::post('products', [DMarketCatalogController::class, 'storeProduct'])->name('products.store');
    Route::post('offers', [DMarketCatalogController::class, 'storeOffer'])->name('offers.store');
});
