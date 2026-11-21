<?php

use App\AgentMesh\Http\AgentMeshController;
use App\AgentMesh\Http\PresenceController;
use App\AgentMesh\Http\TaskInboxController;
use App\AgentMesh\Http\ThreadController;
use Illuminate\Support\Facades\Route;

Route::prefix('api/agent-mesh')->name('api.agent-mesh.')->middleware('browser.origin')->group(function () {
    Route::get('/queue', [AgentMeshController::class, 'queue'])->name('queue');
    Route::post('/queue/{corrId}/approve', [AgentMeshController::class, 'approve'])->name('approve');
    Route::post('/queue/{corrId}/reject', [AgentMeshController::class, 'reject'])->name('reject');
    Route::get('/audit', [AgentMeshController::class, 'audit'])->name('audit');
    Route::get('/requests', [AgentMeshController::class, 'requests'])->name('requests');
    Route::get('/overrides', [AgentMeshController::class, 'overrides'])->name('overrides');
    Route::put('/overrides/{endpointId}', [AgentMeshController::class, 'override'])->name('override');
    Route::put('/private', [AgentMeshController::class, 'private'])->name('private');
    Route::get('/repo-bindings', [AgentMeshController::class, 'repoBindings'])->name('repo-bindings');
    Route::put('/repo-bindings', [AgentMeshController::class, 'confirmRepo'])->name('repo-bindings.confirm');
    Route::delete('/repo-bindings', [AgentMeshController::class, 'unbindRepo'])->name('repo-bindings.unbind');
    Route::get('/presence', [PresenceController::class, 'show'])->name('presence');
    Route::put('/presence', [PresenceController::class, 'update'])->name('presence.update');
    Route::get('/schedule/sources', [PresenceController::class, 'sources'])->name('schedule.sources');
    Route::get('/schedule/sources/{id}', [PresenceController::class, 'sourceItems'])->name('schedule.items');
    Route::get('/tasks', [TaskInboxController::class, 'index'])->name('tasks');
    Route::get('/tasks/outbox', [TaskInboxController::class, 'outbox'])->name('tasks.outbox');
    Route::post('/tasks/{id}/accept', [TaskInboxController::class, 'accept'])->whereNumber('id')->name('tasks.accept');
    Route::post('/tasks/{id}/reject', [TaskInboxController::class, 'reject'])->whereNumber('id')->name('tasks.reject');
    Route::post('/tasks/{id}/handover', [TaskInboxController::class, 'handover'])->whereNumber('id')->name('tasks.handover');
    Route::get('/threads', [ThreadController::class, 'index'])->name('threads');
    Route::get('/threads/{id}', [ThreadController::class, 'show'])->whereNumber('id')->name('threads.show');
    Route::post('/threads/{id}/stop', [ThreadController::class, 'stop'])->whereNumber('id')->name('threads.stop');
});
