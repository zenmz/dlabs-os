<?php

use App\Widgets\AiChat\Http\Controllers\AgentConfirmationController;
use App\Widgets\AiChat\Http\Controllers\AiChatController;
use App\Widgets\AiChat\Http\Controllers\AiChatSettingsController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/ai-chat')->name('api.ai-chat.')->middleware('browser.origin')->group(function () {
    Route::get('/models', [AiChatController::class, 'models'])->name('models');
    Route::get('/commands', [AiChatController::class, 'commands'])->name('commands');
    Route::get('/memory', [AiChatController::class, 'memory'])->name('memory');
    Route::put('/memory', [AiChatController::class, 'updateMemory'])->name('memory.update');
    Route::get('/persona', [AiChatController::class, 'persona'])->name('persona');
    Route::put('/persona', [AiChatController::class, 'updatePersona'])->name('persona.update');
    Route::get('/settings', [AiChatSettingsController::class, 'show'])->name('settings');
    Route::put('/settings', [AiChatSettingsController::class, 'update'])->name('settings.update');
    Route::get('/agent/confirmations', [AgentConfirmationController::class, 'index'])->name('agent.confirmations');
    Route::post('/agent/confirmations/{id}/approve', [AgentConfirmationController::class, 'approve'])->name('agent.confirmations.approve');
    Route::post('/agent/confirmations/{id}/reject', [AgentConfirmationController::class, 'reject'])->name('agent.confirmations.reject');
    Route::get('/peer-review', [AiChatController::class, 'peerReview'])->name('peer-review');
    Route::post('/peer-review/{file}/accept', [AiChatController::class, 'acceptPeerReview'])->name('peer-review.accept');
    Route::post('/peer-review/{file}/discard', [AiChatController::class, 'discardPeerReview'])->name('peer-review.discard');
    Route::get('/{session}/state', [AiChatController::class, 'sessionState'])->name('session.state');
    Route::post('/{session}/message', [AiChatController::class, 'sendMessage'])->name('message');
});
