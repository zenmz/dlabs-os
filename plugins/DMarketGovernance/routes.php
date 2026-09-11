<?php

use App\Plugins\DMarketGovernance\Http\Controllers\RootBootstrapController;
use App\Plugins\DMarketGovernance\Http\Controllers\RootCeremonyController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/plugins/dmarket-governance')->name('api.plugins.dmarket-governance.')->group(function () {
    Route::get('root/certs', [RootCeremonyController::class, 'activeCerts'])->name('root-certs.index');

    Route::prefix('root/proposals')->name('root-proposals.')->group(function () {
        Route::get('/', [RootCeremonyController::class, 'index'])->name('index');
        Route::post('/', [RootCeremonyController::class, 'store'])->name('store');
        Route::get('/{requestId}', [RootCeremonyController::class, 'show'])->name('show');
        Route::post('/{requestId}/signatures', [RootCeremonyController::class, 'storeSignature'])->name('signatures.store');
        Route::post('/{requestId}/apply', [RootCeremonyController::class, 'apply'])->name('apply');
        Route::delete('/{requestId}', [RootCeremonyController::class, 'destroy'])->name('destroy');
    });

    Route::prefix('root/bootstrap')->name('root-bootstrap.')->group(function () {
        Route::get('/', [RootBootstrapController::class, 'status'])->name('status');
        Route::post('/', [RootBootstrapController::class, 'store'])->name('store');
    });
});
