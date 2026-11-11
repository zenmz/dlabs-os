<?php

namespace Tests\Feature\Mcp;

use App\Mcp\Tools\WorkspaceAuditLogTool;
use App\Models\WorkspaceActivity;
use App\Support\McpToolRegistry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Laravel\Mcp\Request;
use Tests\TestCase;

class WorkspaceAuditLogToolTest extends TestCase
{
    use RefreshDatabase;

    public function test_workspace_audit_log_tool_registered_in_core_registry(): void
    {
        $registry = $this->app->make(McpToolRegistry::class);
        $classes = $registry->toolClasses();

        $this->assertContains(WorkspaceAuditLogTool::class, $classes);
    }

    public function test_workspace_audit_log_tool_execution(): void
    {
        WorkspaceActivity::create([
            'activity_type' => 'workflow_step_advanced',
            'entity_type' => 'workflow',
            'actor_type' => 'agent',
            'actor_name' => 'Backend Agent',
            'summary' => 'Menyelesaikan modul autentikasi.',
            'severity' => 'success',
        ]);

        WorkspaceActivity::create([
            'activity_type' => 'artifact_attached',
            'entity_type' => 'artifact',
            'actor_type' => 'agent',
            'actor_name' => 'Backend Agent',
            'summary' => 'Melampirkan openapi.json.',
            'severity' => 'info',
        ]);

        $tool = $this->app->make(WorkspaceAuditLogTool::class);

        // 1. Fetch all
        $req = new Request([]);
        $res = $tool->handle($req);
        $data = json_decode($res->content(), true);

        $this->assertTrue($data['ok']);
        $this->assertSame(2, $data['total_retrieved']);
        $this->assertStringContainsString('Menyelesaikan modul autentikasi', $data['timeline_text']);
        $this->assertStringContainsString('Melampirkan openapi.json', $data['timeline_text']);

        // 2. Fetch filtered by entity_type
        $reqFiltered = new Request(['entity_type' => 'workflow']);
        $resFiltered = $tool->handle($reqFiltered);
        $dataFiltered = json_decode($resFiltered->content(), true);

        $this->assertTrue($dataFiltered['ok']);
        $this->assertSame(1, $dataFiltered['total_retrieved']);
        $this->assertSame('workflow', $dataFiltered['activities'][0]['entity_type']);
    }
}
