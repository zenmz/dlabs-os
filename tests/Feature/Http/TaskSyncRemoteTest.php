<?php

namespace Tests\Feature\Http;

use App\Models\WorkspaceTask;
use Carbon\Carbon;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Str;
use Tests\TestCase;

class TaskSyncRemoteTest extends TestCase
{
    use RefreshDatabase;

    public function test_remote_sync_creates_new_task_when_missing(): void
    {
        $uuid = (string) Str::uuid();
        $response = $this->postJson('/api/tasks/sync-remote', [
            'uuid' => $uuid,
            'title' => 'Tugas dari Peer CRDT',
            'description' => 'Disinkronkan via Automerge doc',
            'status' => 'in_progress',
            'priority' => 'high',
            'updated_at' => Carbon::now()->toISOString(),
        ]);

        $response->assertOk();
        $response->assertJsonPath('ok', true);
        $response->assertJsonPath('applied', true);
        $response->assertJsonPath('task.uuid', $uuid);
        $response->assertJsonPath('task.title', 'Tugas dari Peer CRDT');

        $this->assertDatabaseHas('workspace_tasks', [
            'uuid' => $uuid,
            'status' => 'in_progress',
            'priority' => 'high',
        ]);
    }

    public function test_remote_sync_updates_existing_task(): void
    {
        $task = WorkspaceTask::create([
            'title' => 'Judul Lama',
            'status' => 'todo',
        ]);

        $response = $this->postJson('/api/tasks/sync-remote', [
            'uuid' => $task->uuid,
            'title' => 'Judul Diperbarui dari Remote',
            'status' => 'done',
            'updated_at' => Carbon::now()->addMinute()->toISOString(),
        ]);

        $response->assertOk();
        $response->assertJsonPath('applied', true);
        $response->assertJsonPath('task.title', 'Judul Diperbarui dari Remote');
        $response->assertJsonPath('task.status', 'done');

        $task->refresh();
        $this->assertSame('Judul Diperbarui dari Remote', $task->title);
        $this->assertSame('done', $task->status);
        $this->assertNotNull($task->completed_at);
    }
}
