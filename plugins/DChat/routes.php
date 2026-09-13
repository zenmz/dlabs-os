<?php

use App\Plugins\DChat\Http\Controllers\NodeController;
use App\Plugins\DChat\Http\Controllers\PackageTransferController;
use App\Plugins\DChat\Http\Middleware\VerifyBrowserOrigin;
use Illuminate\Support\Facades\Route;

// Tak ada route-model binding di sini (kiriman dialamati `job_id` ULID dan node
// `endpoint_id` 64-hex, bukan id lokal), jadi SubstituteBindings tak diperlukan —
// beda dari DWebEnv/DCode.
Route::prefix('api/plugins/dchat')->name('api.plugins.dchat.')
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

        Route::get('/packages', [PackageTransferController::class, 'packages'])->name('packages.index');
        Route::post('/offers', [PackageTransferController::class, 'offer'])->name('offers.store');

        Route::get('/jobs', [PackageTransferController::class, 'jobs'])->name('jobs.index');
        Route::get('/jobs/{jobId}', [PackageTransferController::class, 'job'])->name('jobs.show');
        Route::post('/jobs/{jobId}/accept', [PackageTransferController::class, 'accept'])->name('jobs.accept');
        Route::post('/jobs/{jobId}/decline', [PackageTransferController::class, 'decline'])->name('jobs.decline');
    });
