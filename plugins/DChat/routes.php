<?php

use App\Plugins\DChat\Http\Controllers\GroupController;
use App\Plugins\DChat\Http\Controllers\NodeController;
use App\Plugins\DChat\Http\Controllers\PackageTransferController;
use Illuminate\Support\Facades\Route;

// Tidak ada route-model binding (kiriman dialamati `job_id` ULID dan node `endpoint_id`
// 64-hex, bukan id lokal), jadi SubstituteBindings tidak diperlukan.
Route::prefix('api/plugins/dchat')->name('api.plugins.dchat.')
    ->middleware('browser.origin')
    ->group(function () {
        // Identitas mesin ini.
        Route::get('/self', [NodeController::class, 'self'])->name('self.show');

        // Pengirim yang kirimannya dipasang tanpa ditanya. Mati secara bawaan; hanya
        // bisa dinyalakan dari mesin ini sendiri.
        Route::get('/auto-senders', [NodeController::class, 'autoSenders'])->name('auto.index');
        Route::post('/auto-senders', [NodeController::class, 'allowAutoSender'])->name('auto.store');
        Route::delete('/auto-senders/{endpointId}', [NodeController::class, 'revokeAutoSender'])
            ->where('endpointId', '[0-9a-f]{64}')->name('auto.destroy');

        Route::get('/groups', [GroupController::class, 'index'])->name('groups.index');
        Route::put('/groups/{topic}', [GroupController::class, 'upsert'])
            ->where('topic', '[0-9a-f]{64}')->name('groups.upsert');
        Route::delete('/groups/{topic}', [GroupController::class, 'destroy'])
            ->where('topic', '[0-9a-f]{64}')->name('groups.destroy');

        Route::get('/packages', [PackageTransferController::class, 'packages'])->name('packages.index');
        Route::post('/offers', [PackageTransferController::class, 'offer'])->name('offers.store');

        Route::get('/jobs', [PackageTransferController::class, 'jobs'])->name('jobs.index');
        Route::get('/jobs/{jobId}', [PackageTransferController::class, 'job'])->name('jobs.show');
        Route::post('/jobs/{jobId}/accept', [PackageTransferController::class, 'accept'])->name('jobs.accept');
        Route::post('/jobs/{jobId}/decline', [PackageTransferController::class, 'decline'])->name('jobs.decline');
    });
