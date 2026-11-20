<?php

use App\Widgets\Greeting\Http\Controllers\GreetingController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/greeting')->name('api.greeting.')->middleware('browser.origin')->group(function () {
    Route::get('/quip', [GreetingController::class, 'quip'])->name('quip');
    Route::post('/quip/refresh', [GreetingController::class, 'refreshQuip'])->name('quip.refresh');
});
