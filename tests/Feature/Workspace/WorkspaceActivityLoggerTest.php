<?php

namespace Tests\Feature\Workspace;

use App\Models\WorkspaceActivity;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pService;
use App\Services\Workflow\WorkflowArtifactService;
use App\Services\Workflow\WorkflowStateMachine;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\File;
use Mockery;
use Tests\TestCase;

class WorkspaceActivityLoggerTest extends TestCase
{
    use RefreshDatabase;

    private string $tempBlobDir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->tempBlobDir = storage_path('testing_blobs_act_'.uniqid());
        config(['p2p.blob_dir' => $this->tempBlobDir]);
        if (! is_dir($this->tempBlobDir)) {
            mkdir($this->tempBlobDir, 0755, true);
        }

        $p2pMock = Mockery::mock(P2pService::class)->makePartial();
        $p2pMock->shouldReceive('blobPin')->andReturn(true);
        $this->app->instance(P2pService::class, $p2pMock);
    }

    protected function tearDown(): void
    {
        if (is_dir($this->tempBlobDir)) {
            File::deleteDirectory($this->tempBlobDir);
        }
        parent::tearDown();
    }

    public function test_workflow_lifecycle_records_activities(): void
    {
        $stateMachine = $this->app->make(WorkflowStateMachine::class);

        // 1. Create workflow
        $wf = $stateMachine->createWorkflow('Test Workflow Pipeline', 'Deskripsi alur', [], [], 'Alice User');
        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'workflow_started',
            'entity_type' => 'workflow',
            'entity_id' => $wf->id,
            'actor_name' => 'Alice User',
        ]);

        // 2. Advance step
        $stateMachine->advanceStep($wf, ['summary' => 'Desain arsitektur selesai.']);
        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'workflow_step_advanced',
            'entity_type' => 'workflow',
            'entity_id' => $wf->id,
            'actor_name' => 'architect',
        ]);

        // 3. Pause & Resume
        $stateMachine->pauseWorkflow($wf);
        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'workflow_paused',
            'entity_type' => 'workflow',
            'severity' => 'warning',
        ]);

        $stateMachine->resumeWorkflow($wf);
        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'workflow_resumed',
            'entity_type' => 'workflow',
        ]);
    }

    public function test_task_operations_record_activities(): void
    {
        // 1. Create task via API
        $res = $this->postJson('/api/tasks', [
            'title' => 'Buat Fitur Pembayaran',
            'priority' => 'high',
        ]);
        $res->assertCreated();
        $taskId = $res->json('id');

        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'task_created',
            'entity_type' => 'task',
            'entity_id' => $taskId,
        ]);

        // 2. Update task status
        $this->putJson("/api/tasks/{$taskId}", [
            'status' => 'in_progress',
        ])->assertOk();

        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'task_status_changed',
            'entity_type' => 'task',
            'entity_id' => $taskId,
        ]);

        // 3. Delete task
        $this->deleteJson("/api/tasks/{$taskId}")->assertOk();
        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'task_deleted',
            'entity_type' => 'task',
            'entity_id' => $taskId,
        ]);
    }

    public function test_artifact_attachment_records_activity(): void
    {
        $service = $this->app->make(WorkflowArtifactService::class);
        $artifact = $service->storeContent(
            name: 'schema.sql',
            content: 'CREATE TABLE test (id INT);',
            creatorName: 'Database Agent'
        );

        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'artifact_attached',
            'entity_type' => 'artifact',
            'entity_id' => $artifact->id,
            'actor_name' => 'Database Agent',
        ]);
    }
}
