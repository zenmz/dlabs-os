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
        $this->stateMachine = new WorkflowStateMachine();
    }

    public function test_membuat_workflow_dengan_pipeline_standar_empat_tahap(): void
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

    public function test_transisi_estafet_seluruh_tahap_hingga_selesai(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Pipeline Estafet');

        // Tahap 1: Arsitek
        $this->assertSame(0, $workflow->current_step_index);
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'spec_url' => 'docs/architecture/spec-auth.md',
            'notes' => 'Gunakan Ed25519 dan P2P Mailbox opaque',
        ]);
        $this->assertSame(1, $workflow->current_step_index);
        $this->assertSame('backend', $workflow->steps[1]['role']);
        $this->assertSame('in_progress', $workflow->steps[1]['status']);
        $this->assertSame('completed', $workflow->steps[0]['status']);

        // Tahap 2: Backend
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'api' => '/api/p2p/auth',
            'migration' => 'create_auth_keys_table',
        ]);
        $this->assertSame(2, $workflow->current_step_index);
        $this->assertSame('frontend', $workflow->steps[2]['role']);

        // Tahap 3: Frontend
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'component' => 'AuthDialog.svelte',
        ]);
        $this->assertSame(3, $workflow->current_step_index);
        $this->assertSame('qa', $workflow->steps[3]['role']);

        // Tahap 4: QA (langkah terakhir)
        $workflow = $this->stateMachine->advanceStep($workflow, [
            'test_results' => '12 passed, 0 failed',
        ]);

        $this->assertSame('completed', $workflow->status);
        $this->assertNotNull($workflow->completed_at);
        $this->assertCount(4, $workflow->context['step_outputs']);
    }

    public function test_kegagalan_langkah_menandai_workflow_failed(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Pipeline Gagal');
        $workflow = $this->stateMachine->failCurrentStep($workflow, 'Kompatibilitas kernel tidak terpenuhi');

        $this->assertSame('failed', $workflow->status);
        $this->assertSame('failed', $workflow->steps[0]['status']);
        $this->assertSame('Kompatibilitas kernel tidak terpenuhi', $workflow->steps[0]['output']['error']);
    }

    public function test_pause_dan_resume_workflow(): void
    {
        $workflow = $this->stateMachine->createWorkflow('Pipeline Pause');

        $workflow = $this->stateMachine->pauseWorkflow($workflow);
        $this->assertSame('paused', $workflow->status);

        $this->expectException(InvalidArgumentException::class);
        $this->stateMachine->advanceStep($workflow, ['output' => 'harus gagal']);

        $workflow = $this->stateMachine->resumeWorkflow($workflow);
        $this->assertSame('active', $workflow->status);
    }

    public function test_relasi_antara_workflow_dan_workspace_task(): void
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
