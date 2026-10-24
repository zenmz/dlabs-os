<?php

use App\Widgets\AiChat\Http\Controllers\AiChatController;
use App\Widgets\AiChat\Http\Controllers\AiChatSettingsController;
use Illuminate\Support\Facades\Route;

// API chat AI desktop (widget ai-chat). URI + nama route DIJAGA identik dengan
// definisi lama di routes/desktop.php (api/ai-chat/*, api.ai-chat.*) supaya
// tidak ada perubahan kontrak — hanya lokasi + FQN controller yang bergeser.
Route::prefix('api/ai-chat')->name('api.ai-chat.')->middleware('browser.origin')->group(function () {
    Route::get('/models', [AiChatController::class, 'models'])->name('models');
    Route::get('/commands', [AiChatController::class, 'commands'])->name('commands');
    Route::get('/memory', [AiChatController::class, 'memory'])->name('memory');
    Route::put('/memory', [AiChatController::class, 'updateMemory'])->name('memory.update');
    Route::get('/persona', [AiChatController::class, 'persona'])->name('persona');
    Route::put('/persona', [AiChatController::class, 'updatePersona'])->name('persona.update');
    Route::get('/settings', [AiChatSettingsController::class, 'show'])->name('settings');
    Route::put('/settings', [AiChatSettingsController::class, 'update'])->name('settings.update');
    Route::post('/{session}/message', [AiChatController::class, 'sendMessage'])->name('message');
});
