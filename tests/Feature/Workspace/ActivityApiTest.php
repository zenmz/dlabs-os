<?php

namespace Tests\Feature\Workspace;

use App\Models\WorkspaceActivity;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class ActivityApiTest extends TestCase
{
    use RefreshDatabase;

    public function test_api_activities_index_and_filters(): void
    {
        WorkspaceActivity::create([
            'activity_type' => 'workflow_started',
            'entity_type' => 'workflow',
            'entity_uuid' => 'wf-uuid-1',
            'actor_type' => 'user',
            'actor_name' => 'Alice User',
            'summary' => 'Memulai alur kerja',
            'severity' => 'info',
        ]);

        WorkspaceActivity::create([
            'activity_type' => 'workflow_step_advanced',
            'entity_type' => 'workflow',
            'entity_uuid' => 'wf-uuid-1',
            'actor_type' => 'agent',
            'actor_name' => 'Architect Agent',
            'summary' => 'Menyelesaikan langkah arsitektur',
            'severity' => 'success',
        ]);

        WorkspaceActivity::create([
            'activity_type' => 'task_created',
            'entity_type' => 'task',
            'entity_uuid' => 'task-uuid-1',
            'actor_type' => 'agent',
            'actor_name' => 'Backend Agent',
            'summary' => 'Membuat task backend',
            'severity' => 'info',
        ]);

        // 1. Fetch all
        $res = $this->getJson('/api/workspace/activities');
        $res->assertOk()
            ->assertJsonPath('ok', true)
            ->assertJsonCount(3, 'activities')
            ->assertJsonPath('summary.total', 3)
            ->assertJsonPath('summary.by_actor.agent', 2)
            ->assertJsonPath('summary.by_actor.user', 1)
            ->assertJsonPath('summary.by_entity.workflow', 2)
            ->assertJsonPath('summary.by_entity.task', 1);

        // 2. Filter by entity_type
        $filterEntity = $this->getJson('/api/workspace/activities?entity_type=task');
        $filterEntity->assertOk()
            ->assertJsonCount(1, 'activities')
            ->assertJsonPath('activities.0.activity_type', 'task_created');

        // 3. Filter by actor_type
        $filterActor = $this->getJson('/api/workspace/activities?actor_type=user');
        $filterActor->assertOk()
            ->assertJsonCount(1, 'activities')
            ->assertJsonPath('activities.0.actor_name', 'Alice User');

        // 4. Filter by entity_uuid
        $filterUuid = $this->getJson('/api/workspace/activities?entity_uuid=wf-uuid-1');
        $filterUuid->assertOk()
            ->assertJsonCount(2, 'activities');
    }

    public function test_api_activity_show(): void
    {
        $activity = WorkspaceActivity::create([
            'activity_type' => 'artifact_attached',
            'entity_type' => 'artifact',
            'actor_type' => 'agent',
            'actor_name' => 'QA Agent',
            'summary' => 'Melampirkan laporan bug trace.',
            'severity' => 'warning',
        ]);

        $res = $this->getJson("/api/workspace/activities/{$activity->uuid}");
        $res->assertOk()
            ->assertJsonPath('ok', true)
            ->assertJsonPath('activity.uuid', $activity->uuid)
            ->assertJsonPath('activity.actor_name', 'QA Agent')
            ->assertJsonPath('activity.timeline_variant', 'muted');

        $this->getJson('/api/workspace/activities/non-existent-uuid')
            ->assertNotFound();
    }
}
