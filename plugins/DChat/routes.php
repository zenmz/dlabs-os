<?php

use App\Plugins\DChat\Http\Controllers\GroupController;
use App\Plugins\DChat\Http\Controllers\NodeController;
use App\Plugins\DChat\Http\Controllers\PackageTransferController;
use Illuminate\Support\Facades\Route;

// No route-model binding (transfers are addressed by ULID `job_id`, nodes by 64-hex `endpoint_id`), so SubstituteBindings is not needed.
Route::prefix('api/plugins/dchat')->name('api.plugins.dchat.')
    ->middleware('browser.origin')
    ->group(function () {
        // This machine's identity.
        Route::get('/self', [NodeController::class, 'self'])->name('self.show');

        // Senders whose transfers install without asking; off by default, enableable only from this machine.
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
