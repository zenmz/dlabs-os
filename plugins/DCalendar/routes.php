<?php

use App\Plugins\DCalendar\Http\Controllers\EventController;
use App\Plugins\DCalendar\Http\Controllers\PreferenceController;
use App\Plugins\DCalendar\Http\Controllers\ProposalController;
use App\Plugins\DCalendar\Http\Controllers\ReminderController;
use Illuminate\Routing\Middleware\SubstituteBindings;
use Illuminate\Support\Facades\Route;

Route::prefix('api/plugins/dcalendar')->name('api.plugins.dcalendar.')->middleware(['browser.origin', SubstituteBindings::class])->group(function () {
    Route::get('/events', [EventController::class, 'index'])->name('events.index');
    Route::post('/events', [EventController::class, 'store'])->name('events.store');
    Route::put('/events/{event}', [EventController::class, 'update'])->name('events.update');
    Route::delete('/events/{event}', [EventController::class, 'destroy'])->name('events.destroy');
    Route::get('/projects', [EventController::class, 'projects'])->name('projects.index');
    Route::get('/reminders/upcoming', [ReminderController::class, 'upcoming'])->name('reminders.upcoming');
    Route::get('/reminders/missed', [ReminderController::class, 'missed'])->name('reminders.missed');
    Route::post('/reminders/claim', [ReminderController::class, 'claim'])->name('reminders.claim');
    Route::post('/reminders/dismiss', [ReminderController::class, 'dismiss'])->name('reminders.dismiss');
    Route::get('/proposals', [ProposalController::class, 'index'])->name('proposals.index');
    Route::post('/proposals/{proposal}/accept', [ProposalController::class, 'accept'])->name('proposals.accept');
    Route::post('/proposals/{proposal}/reject', [ProposalController::class, 'reject'])->name('proposals.reject');
    Route::get('/preferences', [PreferenceController::class, 'show'])->name('preferences.show');
    Route::put('/preferences', [PreferenceController::class, 'update'])->name('preferences.update');
});
