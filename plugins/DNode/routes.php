<?php

use App\Plugins\DNode\Http\Controllers\NodeController;
use App\Plugins\DNode\Http\Controllers\PushController;
use App\Plugins\DNode\Http\Middleware\VerifyBrowserOrigin;
use Illuminate\Support\Facades\Route;

// Tak ada route-model binding di sini (kiriman dialamati `job_id` ULID dan node
// `endpoint_id` 64-hex, bukan id lokal), jadi SubstituteBindings tak diperlukan —
// beda dari DWebEnv/DCode.
Route::prefix('api/plugins/dnode')->name('api.plugins.dnode.')
    ->middleware([VerifyBrowserOrigin::class])
    ->group(function () {
        // Identitas mesin ini.
        Route::get('/self', [NodeController::class, 'self'])->name('self.show');

        // Pengirim yang kirimannya dipasang tanpa ditanya. Mati secara bawaan; hanya
        // bisa dinyalakan dari mesin ini sendiri.
        Route::get('/auto-senders', [NodeController::class, 'autoSenders'])->name('auto.index');
        Route::post('/auto-senders', [NodeController::class, 'allowAutoSender'])->name('auto.store');
        Route::delete('/auto-senders/{endpointId}', [NodeController::class, 'revokeAutoSender'])
            ->where('endpointId', '[0-9a-f]{64}')->name('auto.destroy');

        Route::get('/packages', [PushController::class, 'packages'])->name('packages.index');
        Route::post('/offers', [PushController::class, 'offer'])->name('offers.store');

        Route::get('/jobs', [PushController::class, 'jobs'])->name('jobs.index');
        Route::get('/jobs/{jobId}', [PushController::class, 'job'])->name('jobs.show');
        Route::post('/jobs/{jobId}/accept', [PushController::class, 'accept'])->name('jobs.accept');
        Route::post('/jobs/{jobId}/decline', [PushController::class, 'decline'])->name('jobs.decline');
    });
