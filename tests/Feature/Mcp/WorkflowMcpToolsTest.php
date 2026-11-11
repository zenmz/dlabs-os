<?php

namespace Tests\Feature\Mcp;

use App\Mcp\Tools\WorkflowAdvanceTool;
use App\Mcp\Tools\WorkflowCreateTool;
use App\Mcp\Tools\WorkflowListTool;
use App\Mcp\Tools\WorkflowStatusTool;
use App\Models\WorkspaceWorkflow;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Laravel\Mcp\Request as McpRequest;
use Mockery;
use Tests\TestCase;

class WorkflowMcpToolsTest extends TestCase
{
    use RefreshDatabase;

    public function test_workflow_create_tool_membuat_pipeline(): void
    {
        $tool = app(WorkflowCreateTool::class);
        $response = $tool->handle(new McpRequest([
            'title' => 'Implementasi Modul Pembayaran',
            'description' => 'Pipeline multi-agen dari spek hingga QA',
            'initial_context' => ['repo' => 'dlabs-os/core'],
        ]), app(WorkflowStateMachine::class));

        $data = json_decode((string) $response->content(), true);
        $this->assertTrue($data['ok']);
        $this->assertNotEmpty($data['workflow']['uuid']);
        $this->assertSame(4, $data['workflow']['total_steps']);

        $this->assertDatabaseHas('workspace_workflows', [
            'title' => 'Implementasi Modul Pembayaran',
            'status' => 'active',
        ]);
    }

    public function test_workflow_status_tool_menampilkan_stepper(): void
    {
        $stateMachine = app(WorkflowStateMachine::class);
        $workflow = $stateMachine->createWorkflow('Workflow Status Test');

        $tool = app(WorkflowStatusTool::class);
        $response = $tool->handle(new McpRequest([
            'workflow_uuid' => $workflow->uuid,
        ]));

        $data = json_decode((string) $response->content(), true);
        $this->assertTrue($data['ok']);
        $this->assertSame($workflow->uuid, $data['workflow']['uuid']);
        $this->assertStringContainsString('Step 1:', $data['workflow']['stepper_summary']);
    }

    public function test_workflow_advance_tool_memajukan_alur_kerja(): void
    {
        $mockP2p = Mockery::mock(P2pService::class);
        $mockAgent = Mockery::mock(P2pAgentService::class);
        $mockAgent->shouldReceive('listPeerAgents')->andReturn([]);
        $mockAgent->shouldReceive('selfEndpointId')->andReturn(str_repeat('a', 64));

        $this->app->instance(P2pService::class, $mockP2p);
        $this->app->instance(P2pAgentService::class, $mockAgent);

        $stateMachine = app(WorkflowStateMachine::class);
        $workflow = $stateMachine->createWorkflow('Workflow Advance Test');

        $handoverService = app(P2pTaskHandoverService::class);
        $tool = app(WorkflowAdvanceTool::class);

        $response = $tool->handle(new McpRequest([
            'workflow_uuid' => $workflow->uuid,
            'summary' => 'Spesifikasi arsitektur telah selesai.',
            'artifacts' => ['docs/architecture/spec.md'],
        ]), $stateMachine, $mockAgent, $handoverService);

        $data = json_decode((string) $response->content(), true);
        $this->assertTrue($data['ok']);
        $this->assertSame(1, $data['workflow']['current_step_index']);

        $workflow->refresh();
        $this->assertSame(1, $workflow->current_step_index);
        $this->assertSame('backend', $workflow->currentStep()['role']);
    }

    public function test_workflow_list_tool_menampilkan_daftar(): void
    {
        $stateMachine = app(WorkflowStateMachine::class);
        $stateMachine->createWorkflow('Workflow Aktif 1');
        $wf2 = $stateMachine->createWorkflow('Workflow Aktif 2');
        $stateMachine->failCurrentStep($wf2, 'Gagal');

        $tool = app(WorkflowListTool::class);
        $response = $tool->handle(new McpRequest([
            'status' => 'active',
        ]));

        $data = json_decode((string) $response->content(), true);
        $this->assertTrue($data['ok']);
        $this->assertSame(2, $data['summary']['total']);
        $this->assertSame(1, $data['summary']['active']);
        $this->assertCount(1, $data['workflows']);
        $this->assertSame('Workflow Aktif 1', $data['workflows'][0]['title']);
    }
}
