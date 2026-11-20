<?php

namespace Tests\Unit;

use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Foundation\Testing\RefreshDatabase;
use InvalidArgumentException;
use Tests\TestCase;

class WorkflowStateMachineTest extends TestCase
{
    use RefreshDatabase;

    private WorkflowStateMachine $stateMachine;

    protected function setUp(): void
    {
        parent::setUp();
        $this->stateMachine = new WorkflowStateMachine;
    }

    public function test_creates_workflow_with_standard_four_stage_pipeline(): void
    {
        $workflow = $this->stateMachine->createWorkflow(
            'Pengembangan Fitur Otentikasi P2P',
            'Alur lengkap arsitektur hingga QA',
            [],
            ['repo' => 'dlabs-os/core'],
            'Alice'
        );

        $this->assertInstanceOf(WorkspaceWorkflow::class, $workflow);
        $this->assertNotNull($workflow->uuid);
        $this->assertSame('active', $workflow->status);
        $this->assertSame(0, $workflow->current_step_index);
        $this->assertCount(4, $workflow->steps);
        $this->assertSame('architect', $workflow->steps[0]['role']);
        $this->assertSame('in_progress', $workflow->steps[0]['status']);
        $this->assertSame('pending', $workflow->steps[1]['status']);
        $this->assertSame('Alice', $workflow->created_by);
        $this->assertSame('dlabs-os/core', $workflow->context['repo']);
    }

    public function test_relay_transition_through_all_stages_to_completion(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Pipeline Estafet');

        // Stage 1: Architect
        $this->assertSame(0, $workflow->current_step_index);
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'spec_url' => 'docs/architecture/spec-auth.md',
            'notes' => 'Gunakan Ed25519 dan P2P Mailbox opaque',
        ]);
        $this->assertSame(1, $workflow->current_step_index);
        $this->assertSame('backend', $workflow->steps[1]['role']);
        $this->assertSame('in_progress', $workflow->steps[1]['status']);
        $this->assertSame('completed', $workflow->steps[0]['status']);

        // Stage 2: Backend
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'api' => '/api/p2p/auth',
            'migration' => 'create_auth_keys_table',
        ]);
        $this->assertSame(2, $workflow->current_step_index);
        $this->assertSame('frontend', $workflow->steps[2]['role']);

        // Stage 3: Frontend
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'component' => 'AuthDialog.svelte',
        ]);
        $this->assertSame(3, $workflow->current_step_index);
        $this->assertSame('qa', $workflow->steps[3]['role']);

        // Stage 4: QA (last step)
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'test_results' => '12 passed, 0 failed',
        ]);

        $this->assertSame('completed', $workflow->status);
        $this->assertNotNull($workflow->completed_at);
        $this->assertCount(4, $workflow->context['step_outputs']);
    }

    public function test_step_failure_marks_workflow_failed(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Pipeline Gagal');
        $workflow = $this->stateMachine->failCurrentStep($workflow, 'Kompatibilitas kernel tidak terpenuhi');

        $this->assertSame('failed', $workflow->status);
        $this->assertSame('failed', $workflow->steps[0]['status']);
        $this->assertSame('Kompatibilitas kernel tidak terpenuhi', $workflow->steps[0]['output']['error']);
    }

    public function test_pause_and_resume_workflow(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Pipeline Pause');

        $workflow = $this->stateMachine->pauseWorkflow($workflow);
        $this->assertSame('paused', $workflow->status);

        $this->expectException(InvalidArgumentException::class);
        $this->stateMachine->advanceStep($workflow, ['output' => 'harus gagal']);

        $workflow = $this->stateMachine->resumeWorkflow($workflow);
        $this->assertSame('active', $workflow->status);
    }

    public function test_relation_between_workflow_and_workspace_task(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Workflow dengan Task');

        $task = WorkspaceTask::create([
            'workflow_id' => $workflow->id,
            'workflow_step_id' => $workflow->steps[0]['step_id'],
            'title' => 'Tugas Langkah 1',
            'status' => 'in_progress',
        ]);

        $this->assertTrue($workflow->tasks->contains($task));
        $this->assertSame($workflow->id, $task->workflow->id);
    }
}
