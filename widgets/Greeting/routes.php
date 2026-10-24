<?php

use App\Widgets\Greeting\Http\Controllers\GreetingController;
use Illuminate\Support\Facades\Route;

// API widget greeting (pantun harian AI). Di-load di luar grup 'web' oleh
// GreetingServiceProvider (seperti route plugin/ai-chat) — dipanggil via fetch,
// tak butuh sesi/CSRF (URI api/greeting/* juga di-exempt CSRF di bootstrap/app.php).
Route::prefix('api/greeting')->name('api.greeting.')->middleware('browser.origin')->group(function () {
    Route::get('/quip', [GreetingController::class, 'quip'])->name('quip');
    Route::post('/quip/refresh', [GreetingController::class, 'refreshQuip'])->name('quip.refresh');
});
