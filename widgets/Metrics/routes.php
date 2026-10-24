<?php

use App\Widgets\Metrics\Http\Controllers\MetricsController;
use Illuminate\Support\Facades\Route;

// API widget metrics — di-load di luar grup 'web' oleh MetricsServiceProvider (seperti
// route widget greeting/ai-chat), dipanggil via fetch. GET-only (safe method), tak butuh
// sesi/CSRF. Hanya /info (base daemon utk browser); data metrik langsung dari metricsd.
Route::prefix('api/metrics')->name('api.metrics.')->middleware('browser.origin')->group(function () {
    Route::get('/info', [MetricsController::class, 'info'])->name('info');
});
