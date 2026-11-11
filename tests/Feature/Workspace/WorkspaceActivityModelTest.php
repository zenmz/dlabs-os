<?php

namespace Tests\Feature\Workspace;

use App\Models\WorkspaceActivity;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class WorkspaceActivityModelTest extends TestCase
{
    use RefreshDatabase;

    public function test_workspace_activity_creation_and_attributes(): void
    {
        $activity = WorkspaceActivity::create([
            'activity_type' => 'workflow_step_advanced',
            'entity_type' => 'workflow',
            'entity_id' => 10,
            'entity_uuid' => 'wf-uuid-1',
            'actor_type' => 'agent',
            'actor_name' => 'Architect Agent',
            'summary' => 'Menyelesaikan tahapan arsitektur sistem.',
            'details' => ['step_index' => 0, 'duration' => 120],
            'severity' => 'success',
        ]);

        $this->assertNotNull($activity->uuid);
        $this->assertSame('workflow_step_advanced', $activity->activity_type);
        $this->assertTrue($activity->isAgent());
        $this->assertFalse($activity->isUser());
        $this->assertSame('success', $activity->timelineVariant());
        $this->assertSame('⚡', $activity->icon());
        $this->assertSame(120, $activity->details['duration']);

        $errorActivity = WorkspaceActivity::create([
            'activity_type' => 'task_failed',
            'entity_type' => 'task',
            'actor_type' => 'user',
            'actor_name' => 'Admin User',
            'summary' => 'Pengujian gagal pada lingkungan lokal.',
            'severity' => 'error',
        ]);

        $this->assertTrue($errorActivity->isUser());
        $this->assertSame('danger', $errorActivity->timelineVariant());
        $this->assertSame('📋', $errorActivity->icon());
    }
}
