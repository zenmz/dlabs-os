<?php

namespace Tests\Feature\Http;

use App\Models\WorkspaceWorkflow;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class WorkflowControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_mengambil_daftar_workflow_dan_summary(): void
    {
        $stateMachine = app(WorkflowStateMachine::class);
        $stateMachine->createWorkflow('Workflow Satu');
        $stateMachine->createWorkflow('Workflow Dua');

        $response = $this->getJson('/api/workspace/workflows');

        $response->assertOk();
        $response->assertJsonPath('ok', true);
        $response->assertJsonPath('summary.total', 2);
        $response->assertJsonPath('summary.active', 2);
        $this->assertCount(2, $response->json('workflows'));
    }

    public function test_membuat_workflow_baru_via_post(): void
    {
        $response = $this->postJson('/api/workspace/workflows', [
            'title' => 'Workflow REST Baru',
            'description' => 'Dibuat melalui API UI desktop',
            'initial_context' => ['tag' => 'v1.0'],
        ]);

        $response->assertCreated();
        $response->assertJsonPath('ok', true);
        $response->assertJsonPath('workflow.title', 'Workflow REST Baru');
        $this->assertDatabaseHas('workspace_workflows', [
            'title' => 'Workflow REST Baru',
            'status' => 'active',
        ]);
    }

    public function test_melihat_detail_workflow_berdasarkan_uuid(): void
    {
        $stateMachine = app(WorkflowStateMachine::class);
        $workflow = $stateMachine->createWorkflow('Detail Test');

        $response = $this->getJson("/api/workspace/workflows/{$workflow->uuid}");

        $response->assertOk();
        $response->assertJsonPath('ok', true);
        $response->assertJsonPath('workflow.uuid', $workflow->uuid);
        $response->assertJsonPath('workflow.title', 'Detail Test');
        $this->assertCount(4, $response->json('workflow.steps'));
    }

    public function test_memajukan_alur_kerja_via_post_advance(): void
    {
        $stateMachine = app(WorkflowStateMachine::class);
        $workflow = $stateMachine->createWorkflow('Advance Test');

        $response = $this->postJson("/api/workspace/workflows/{$workflow->uuid}/advance", [
            'summary' => 'Arsitektur modul berhasil disusun.',
            'artifacts' => ['spec.md'],
        ]);

        $response->assertOk();
        $response->assertJsonPath('ok', true);
        $response->assertJsonPath('workflow.current_step_index', 1);

        $workflow->refresh();
        $this->assertSame(1, $workflow->current_step_index);
        $this->assertSame('backend', $workflow->currentStep()['role']);
    }

    public function test_pause_dan_resume_alur_kerja(): void
    {
        $stateMachine = app(WorkflowStateMachine::class);
        $workflow = $stateMachine->createWorkflow('Control Test');

        $pauseRes = $this->postJson("/api/workspace/workflows/{$workflow->uuid}/pause");
        $pauseRes->assertOk();
        $pauseRes->assertJsonPath('workflow.status', 'paused');

        $resumeRes = $this->postJson("/api/workspace/workflows/{$workflow->uuid}/resume");
        $resumeRes->assertOk();
        $resumeRes->assertJsonPath('workflow.status', 'active');
    }
}
