<?php

use App\Widgets\Metrics\Http\Controllers\MetricsController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/metrics')->name('api.metrics.')->middleware('browser.origin')->group(function () {
    Route::get('/info', [MetricsController::class, 'info'])->name('info');
});
