<?php

namespace Tests\Feature;

use App\Mcp\Tools\TaskCreateTool;
use App\Mcp\Tools\TaskListTool;
use App\Mcp\Tools\TaskUpdateTool;
use App\Models\WorkspaceTask;
use App\Support\McpToolRegistry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Laravel\Mcp\Request;
use Tests\TestCase;

class WorkspaceTaskTest extends TestCase
{
    use RefreshDatabase;

    public function test_task_tools_are_registered_in_core_mcp_registry(): void
    {
        $registry = $this->app->make(McpToolRegistry::class);
        $classes = $registry->toolClasses();

        $this->assertContains(TaskListTool::class, $classes);
        $this->assertContains(TaskCreateTool::class, $classes);
        $this->assertContains(TaskUpdateTool::class, $classes);
    }

    public function test_api_tasks_crud_cycle(): void
    {
        // 1. Create
        $response = $this->postJson('/api/tasks', [
            'title' => 'Rilis DLabsOS 1.5.0',
            'description' => 'Verifikasi seluruh pengujian dan checklist sebelum rilis.',
            'priority' => 'high',
            'due_date' => '2026-12-01',
            'tags' => ['core', 'release'],
        ]);

        $response->assertCreated();
        $taskId = $response->json('id');
        $this->assertNotNull($taskId);
        $this->assertSame('todo', $response->json('status'));

        // 2. Index
        $listResponse = $this->getJson('/api/tasks');
        $listResponse->assertOk()
            ->assertJsonFragment(['title' => 'Rilis DLabsOS 1.5.0'])
            ->assertJsonPath('summary.total', 1)
            ->assertJsonPath('summary.todo', 1);

        // 3. Show
        $this->getJson("/api/tasks/{$taskId}")
            ->assertOk()
            ->assertJson(['id' => $taskId, 'title' => 'Rilis DLabsOS 1.5.0']);

        // 4. Update
        $this->putJson("/api/tasks/{$taskId}", [
            'status' => 'in_progress',
        ])->assertOk()
            ->assertJson(['id' => $taskId, 'status' => 'in_progress']);

        // 5. Toggle to done
        $this->postJson("/api/tasks/{$taskId}/toggle")
            ->assertOk()
            ->assertJson(['id' => $taskId, 'status' => 'done']);

        $this->assertNotNull(WorkspaceTask::find($taskId)->completed_at);

        // 6. Delete
        $this->deleteJson("/api/tasks/{$taskId}")
            ->assertOk();

        $this->assertNull(WorkspaceTask::find($taskId));
    }

    public function test_mcp_task_create_list_update_cycle(): void
    {
        $createTool = $this->app->make(TaskCreateTool::class);
        $listTool = $this->app->make(TaskListTool::class);
        $updateTool = $this->app->make(TaskUpdateTool::class);

        // 1. Tool Create
        $res = $createTool->handle(new Request([
            'title' => 'Setup CI multi-OS',
            'priority' => 'urgent',
            'tags' => ['devops'],
        ]));
        $data = json_decode($res->content(), true);
        $this->assertTrue($data['ok']);
        $taskId = $data['task']['id'];

        // 2. Tool List
        $listRes = $listTool->handle(new Request(['status' => 'todo']));
        $listData = json_decode($listRes->content(), true);
        $this->assertCount(1, $listData['tasks']);
        $this->assertSame('Setup CI multi-OS', $listData['tasks'][0]['title']);

        // 3. Tool Update
        $updateRes = $updateTool->handle(new Request([
            'id' => $taskId,
            'status' => 'done',
        ]));
        $updateData = json_decode($updateRes->content(), true);
        $this->assertTrue($updateData['ok']);
        $this->assertSame('done', $updateData['task']['status']);
    }

    public function test_dsystem_check_repo_update_via_post_and_get_fallback(): void
    {
        // new POST check endpoint
        $responsePost = $this->postJson('/api/plugins/dsystem/updates/core/check');
        $responsePost->assertOk();
        $this->assertArrayHasKey('state', $responsePost->json());

        // backward-compatible GET route
        $responseGet = $this->getJson('/api/plugins/dsystem/updates/core');
        $responseGet->assertOk();
    }
}
